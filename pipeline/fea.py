"""Voxel linear-elastic FEA (hex8, mm / N / MPa), numpy + scipy only.

Honest scope, stated up front and copied into every result:
* geometry is the B-rep tessellation voxelised at `h` mm (staircase boundary);
* hex8 with full 2x2x2 integration is stiff in bending (shear locking), so the
  solver is calibrated on every run against an Euler-Bernoulli cantilever and
  the ratio is reported next to the numbers it qualifies;
* stresses at holes are smeared over one voxel: peak values are indicative.
"""
import time
import numpy as np
import scipy.sparse as sp
import scipy.sparse.linalg as spla


def hex8_ke(h, E, nu):
    D = E / ((1 + nu) * (1 - 2 * nu)) * np.array([
        [1 - nu, nu, nu, 0, 0, 0], [nu, 1 - nu, nu, 0, 0, 0], [nu, nu, 1 - nu, 0, 0, 0],
        [0, 0, 0, (1 - 2 * nu) / 2, 0, 0], [0, 0, 0, 0, (1 - 2 * nu) / 2, 0], [0, 0, 0, 0, 0, (1 - 2 * nu) / 2]])
    corners = np.array([[0, 0, 0], [1, 0, 0], [1, 1, 0], [0, 1, 0], [0, 0, 1], [1, 0, 1], [1, 1, 1], [0, 1, 1]], float)
    s = corners * 2 - 1
    g = 1 / np.sqrt(3)
    Ke = np.zeros((24, 24))

    def B_at(xi, eta, ze):
        dN = np.zeros((8, 3))
        for a in range(8):
            sx, sy, sz = s[a]
            dN[a] = [sx * (1 + sy * eta) * (1 + sz * ze) / 8, sy * (1 + sx * xi) * (1 + sz * ze) / 8,
                     sz * (1 + sx * xi) * (1 + sy * eta) / 8]
        dN *= 2 / h  # d/dx = (2/h) d/dxi
        B = np.zeros((6, 24))
        for a in range(8):
            x, y, z = dN[a]
            B[:, 3 * a:3 * a + 3] = [[x, 0, 0], [0, y, 0], [0, 0, z], [y, x, 0], [0, z, y], [z, 0, x]]
        return B

    for xi in (-g, g):
        for eta in (-g, g):
            for ze in (-g, g):
                B = B_at(xi, eta, ze)
                Ke += B.T @ D @ B * (h / 2) ** 3
    return Ke, D, B_at(0, 0, 0), corners


def voxelize(tris, h, pad=0.0):
    """Ray parity along +x per (y,z) row. tris: (n,3,3) mm."""
    lo = tris.reshape(-1, 3).min(0) - pad
    hi = tris.reshape(-1, 3).max(0) + pad
    n = np.maximum(1, np.ceil((hi - lo) / h).astype(int))
    xs = lo[0] + (np.arange(n[0]) + 0.5) * h
    ys = lo[1] + (np.arange(n[1]) + 0.5) * h + 1.3e-7
    zs = lo[2] + (np.arange(n[2]) + 0.5) * h + 2.9e-7
    occ = np.zeros((n[0], n[1], n[2]), bool)
    A, Bv, C = tris[:, 0], tris[:, 1], tris[:, 2]
    tymin = np.minimum(np.minimum(A[:, 1], Bv[:, 1]), C[:, 1]); tymax = np.maximum(np.maximum(A[:, 1], Bv[:, 1]), C[:, 1])
    tzmin = np.minimum(np.minimum(A[:, 2], Bv[:, 2]), C[:, 2]); tzmax = np.maximum(np.maximum(A[:, 2], Bv[:, 2]), C[:, 2])
    for j, y in enumerate(ys):
        rowsel = (tymin <= y) & (tymax >= y)
        if not rowsel.any():
            continue
        a, b, c = A[rowsel], Bv[rowsel], C[rowsel]
        zl, zh = tzmin[rowsel], tzmax[rowsel]
        for k, z in enumerate(zs):
            m = (zl <= z) & (zh >= z)
            if not m.any():
                continue
            aa, bb, cc = a[m], b[m], c[m]
            # barycentric in yz
            v0 = cc[:, 1:] - aa[:, 1:]; v1 = bb[:, 1:] - aa[:, 1:]
            v2 = np.array([y, z]) - aa[:, 1:]
            d00 = (v0 * v0).sum(1); d01 = (v0 * v1).sum(1); d11 = (v1 * v1).sum(1)
            d20 = (v2 * v0).sum(1); d21 = (v2 * v1).sum(1)
            den = d00 * d11 - d01 * d01
            ok = np.abs(den) > 1e-18
            u = np.where(ok, (d11 * d20 - d01 * d21) / np.where(ok, den, 1), -1)
            v = np.where(ok, (d00 * d21 - d01 * d20) / np.where(ok, den, 1), -1)
            hit = ok & (u >= 0) & (v >= 0) & (u + v <= 1)
            if not hit.any():
                continue
            xh = (aa[:, 0] + u * (cc[:, 0] - aa[:, 0]) + v * (bb[:, 0] - aa[:, 0]))[hit]
            xh = np.unique(np.round(xh, 7))
            cnt = np.searchsorted(xh, xs, side="left")  # crossings left of each center
            occ[:, j, k] = (cnt % 2) == 1
    return occ, lo, n


def solve(occ, lo, h, E, nu, fixed_fn, load_fn, F_total, direction=(0, 0, -1)):
    t0 = time.time()
    Ke, D, Bc, corners = hex8_ke(h, E, nu)
    nx, ny, nz = occ.shape
    el = np.argwhere(occ)
    if len(el) == 0:
        raise ValueError("no material voxels")
    # node ids on (nx+1)(ny+1)(nz+1) grid, compacted
    off = corners.astype(int)
    gnodes = (el[:, None, :] + off[None, :, :])  # (ne,8,3)
    flat = (gnodes[..., 0] * (ny + 1) + gnodes[..., 1]) * (nz + 1) + gnodes[..., 2]
    uniq, inv = np.unique(flat.ravel(), return_inverse=True)
    conn = inv.reshape(-1, 8)
    nn = len(uniq)
    nxyz = np.stack([uniq // ((ny + 1) * (nz + 1)), (uniq // (nz + 1)) % (ny + 1), uniq % (nz + 1)], 1) * h + lo
    dofs = (conn[:, :, None] * 3 + np.arange(3)[None, None, :]).reshape(-1, 24).astype(np.int32)
    rows = np.repeat(dofs, 24, axis=1).ravel()
    cols = np.tile(dofs, (1, 24)).ravel()
    vals = np.tile(Ke.ravel(), len(el))
    K = sp.csr_matrix((vals, (rows, cols)), shape=(3 * nn, 3 * nn))
    del rows, cols, vals
    fixed_nodes = np.where(fixed_fn(nxyz))[0]
    load_nodes = np.where(load_fn(nxyz))[0]
    if len(fixed_nodes) == 0:
        raise ValueError("no fixed nodes: the support face is not in the voxel model")
    if len(load_nodes) == 0:
        raise ValueError("no loaded nodes: the load face is not in the voxel model")
    f = np.zeros(3 * nn)
    d = np.array(direction, float) / np.linalg.norm(direction)
    for i in range(3):
        f[load_nodes * 3 + i] = F_total * d[i] / len(load_nodes)
    fixed = np.zeros(3 * nn, bool)
    for i in range(3):
        fixed[fixed_nodes * 3 + i] = True
    free = np.where(~fixed)[0]
    Kf = K[free][:, free].tocsc()
    u = np.zeros(3 * nn)
    t1 = time.time()
    try:
        u[free] = spla.spsolve(Kf, f[free], permc_spec="MMD_AT_PLUS_A")
        method = "direct (SuperLU)"
    except MemoryError:
        Mi = sp.diags(1 / Kf.diagonal())
        sol, info = spla.cg(Kf, f[free], M=Mi, rtol=1e-9, maxiter=20000)
        u[free] = sol
        method = f"cg+jacobi (info {info})"
    t2 = time.time()
    ue = u[dofs]  # (ne,24)
    sig = (D @ (Bc @ ue.T)).T  # (ne,6)
    sx, sy, sz, txy, tyz, tzx = sig.T
    vm = np.sqrt(0.5 * ((sx - sy) ** 2 + (sy - sz) ** 2 + (sz - sx) ** 2) + 3 * (txy ** 2 + tyz ** 2 + tzx ** 2))
    U = u.reshape(-1, 3)
    react = (K @ u)[fixed].reshape(-1)
    return dict(el=el, vm=vm, sig=sig, nodes=nxyz, U=U, conn=conn, n_el=len(el), n_dof=3 * nn, n_free=len(free),
                n_fixed=len(fixed_nodes), n_load=len(load_nodes), method=method,
                ms_assemble=round((t1 - t0) * 1e3), ms_solve=round((t2 - t1) * 1e3),
                reaction=float(react.reshape(-1, 3).sum(0)[2]) if len(react) else 0.0)


def calibrate(h, E, nu, L=100.0, b=10.0, t=10.0, P=100.0):
    """Euler-Bernoulli cantilever control: the solver must land near PL^3/3EI."""
    occ = np.ones((int(L / h), int(b / h), int(t / h)), bool)
    lo = np.zeros(3)
    r = solve(occ, lo, h, E, nu, lambda X: X[:, 0] <= 1e-9, lambda X: X[:, 0] >= L - 1e-9, P)
    tip = r["U"][r["nodes"][:, 0] >= L - 1e-9][:, 2].mean()
    I = b * t ** 3 / 12
    exact = -P * L ** 3 / (3 * E * I)
    # shear correction (Timoshenko) for an honest reference
    G = E / (2 * (1 + nu))
    exact_t = exact - P * L / ((5 / 6) * G * b * t)
    root = r["vm"][r["el"][:, 0] == 0].max()
    return dict(L=L, b=b, t=t, P=P, h=h, tip_fe=float(tip), tip_eb=float(exact), tip_timo=float(exact_t),
                ratio=float(tip / exact_t), sigma_root_fe=float(root), sigma_root_eb=float(P * L * (t / 2) / I),
                n_el=r["n_el"], ms=r["ms_solve"])
