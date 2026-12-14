"""x3d.cad hub: from a kernel run to one X3D file that is the hub of the digital thread.

    python3 pipeline/hub.py            # analyse every specimen in runs/, emit hub.x3d + docs data

Reads runs/<name>/{faces.json, run.json, loom.json, part.step} written by
`x3d-bridge run` and `x3d-bridge hub`, plus pipeline/specimens.json (the human
authored intent: material, datums, PMI, load case, shop assumptions).

Every number carries a grade: C measured by a named instrument here, L read or
reasoned (handbook values, emitted-not-evaluated files), S an assumption
(shop rates, cycle-time models). Nothing is promoted.
"""
import hashlib
import json
import math
import re
import sys
import time
import xml.etree.ElementTree as ET
from pathlib import Path

import numpy as np
from scipy import ndimage
from scipy.spatial import cKDTree

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
sys.path.insert(0, str(HERE))
import fea  # noqa: E402

SPEC = json.loads((HERE / "specimens.json").read_text())
SHOP = SPEC["shop"]
MAT = SPEC["material"]


def sha256(p):
    return hashlib.sha256(Path(p).read_bytes()).hexdigest()


def claim(witness, status, grade, value=None, unit=None, expect=None, tol=None, detail="", instrument="x3d.cad hub"):
    return dict(witness=witness, status=status, grade=grade, value=value, unit=unit, expectation=expect,
                tolerance=tol, detail=detail, instrument=instrument)


# --------------------------------------------------------------------------- tape
def parse_tape(path):
    root = ET.parse(path).getroot()
    tape = None
    for ms in root.iter("MetadataSet"):
        if ms.get("DEF") == "mlab:ops" or ms.get("name") == "mlab:ops":
            tape = ms
            break
    ops = []
    for op in tape:
        if op.tag != "MetadataSet":
            continue
        d = {"id": op.get("DEF"), "params": {}}
        for f in op:
            v = f.get("value", "")
            if f.tag == "MetadataString":
                v = [s for s in re.findall(r'"([^"]*)"', v)]
                v = v[0] if len(v) == 1 else v
            else:
                v = [float(x) for x in v.split()]
                v = v[0] if len(v) == 1 else v
            if f.get("name") == "kind":
                d["kind"] = v
            else:
                d["params"][f.get("name")] = v
        ops.append(d)
    title = next((m.get("content") for m in root.iter("meta") if m.get("name") == "title"), path.stem)
    return ops, title, ET.tostring(tape, encoding="unicode")


# --------------------------------------------------------------------------- faces
def face_geom(f):
    P = np.array(f["pos"], float).reshape(-1, 3)
    T = np.array(f["tri"], int).reshape(-1, 3)
    a, b, c = P[T[:, 0]], P[T[:, 1]], P[T[:, 2]]
    cr = np.cross(b - a, c - a)
    area_v = cr.sum(0)
    n = area_v / (np.linalg.norm(area_v) or 1)
    cen = ((a + b + c) / 3 * np.linalg.norm(cr, axis=1)[:, None]).sum(0) / max(np.linalg.norm(cr, axis=1).sum(), 1e-12)
    planar = f["kind"] == "plane"
    off = float(n @ cen)
    flat = float(np.abs(P @ n - off).max()) if planar else None
    return dict(P=P, T=T, n=n, cen=cen, off=off, flat_dev=flat, lo=P.min(0), hi=P.max(0))


def orient_faces(G, q=1e-4):
    """Make B-rep face orientations mutually consistent, then outward.

    Each face's triangles are consistent among themselves (one face, one flag),
    so the unknown is one bit per FACE. Weld vertices across faces, and for
    every edge shared by faces a and b: consistent orientation means a uses it
    as (u,v) and b as (v,u). Same direction => a and b disagree. BFS assigns the
    bits; the global sign is chosen so the signed volume is positive.
    Returns (flipped face indices, conflicts, edges checked).
    """
    key = {}
    vid = []
    for g in G:
        ids = []
        for p in g["P"]:
            k = tuple(np.round(p / q).astype(np.int64))
            ids.append(key.setdefault(k, len(key)))
        vid.append(np.array(ids))
    # directed boundary edges per face (edges used once inside the face)
    use = {}
    for fi, g in enumerate(G):
        T = vid[fi][g["T"]]
        cnt = {}
        for a, b, c in T:
            for u, v in ((a, b), (b, c), (c, a)):
                cnt[(u, v)] = cnt.get((u, v), 0) + 1
        for (u, v), n in cnt.items():
            if (v, u) not in cnt:
                use.setdefault((min(u, v), max(u, v)), []).append((fi, (u, v)))
    nbr = {i: [] for i in range(len(G))}
    for e, lst in use.items():
        for x in range(len(lst)):
            for y in range(x + 1, len(lst)):
                (fa, da), (fb, db) = lst[x], lst[y]
                if fa != fb:
                    same = da == db  # same direction => disagree
                    nbr[fa].append((fb, same))
                    nbr[fb].append((fa, same))
    flip = [None] * len(G)
    conflicts = 0
    for s in range(len(G)):
        if flip[s] is not None:
            continue
        flip[s] = False
        stack = [s]
        while stack:
            a = stack.pop()
            for b, same in nbr[a]:
                want = flip[a] ^ same
                if flip[b] is None:
                    flip[b] = want
                    stack.append(b)
                elif flip[b] != want:
                    conflicts += 1
    for i, g in enumerate(G):
        if flip[i]:
            g["T"] = g["T"][:, ::-1].copy()
    vol = sum(np.einsum("ij,ij->i", g["P"][g["T"][:, 0]], np.cross(g["P"][g["T"][:, 1]], g["P"][g["T"][:, 2]])).sum() for g in G) / 6
    if vol < 0:
        for g in G:
            g["T"] = g["T"][:, ::-1].copy()
        flip = [not f for f in flip]
    for g in G:  # refresh the normal after any flip
        a, b, c = g["P"][g["T"][:, 0]], g["P"][g["T"][:, 1]], g["P"][g["T"][:, 2]]
        av = np.cross(b - a, c - a).sum(0)
        g["n"] = av / (np.linalg.norm(av) or 1)
        g["off"] = float(g["n"] @ g["cen"])
    return [i for i, f in enumerate(flip) if f], conflicts // 2, len(use)


def mass_props(G):
    """Divergence theorem over the per-face oriented triangles (tetra fan from origin)."""
    Ccan = np.array([[2, 1, 1], [1, 2, 1], [1, 1, 2]]) / 120.0
    V = 0.0
    S = np.zeros(3)
    C = np.zeros((3, 3))
    area = 0.0
    for g in G:
        a, b, c = g["P"][g["T"][:, 0]], g["P"][g["T"][:, 1]], g["P"][g["T"][:, 2]]
        det = np.einsum("ij,ij->i", a, np.cross(b, c))
        V += det.sum() / 6
        S += (det[:, None] * (a + b + c)).sum(0) / 24
        A = np.stack([a, b, c], 2)  # (n,3,3) columns a b c
        C += np.einsum("n,nij,jk,nlk->il", det, A, Ccan, A)
        area += 0.5 * np.linalg.norm(np.cross(b - a, c - a), axis=1).sum()
    com = S / V
    Cc = C - V * np.outer(com, com)
    I = np.trace(Cc) * np.eye(3) - Cc
    rho = MAT["density_g_mm3"]
    w, vecs = np.linalg.eigh(I * rho)
    return dict(volume=V, area=area, com=com.tolist(), mass_g=V * rho, inertia=(I * rho).tolist(),
                principal=w.tolist(), axes=vecs.T.tolist())


# --------------------------------------------------------------------------- intent volume
def span_from(note, default):
    m = re.search(r"span ([\-\d.]+)\.\.([\-\d.]+)", note or "")
    return (float(m.group(1)), float(m.group(2))) if m else default


def intent_volumes(ops, steps):
    """Each op's intended signed volume (mm^3), from the tape alone."""
    st = {s["op"]: s for s in steps}
    base_thick = None
    rows = []
    for op in ops:
        p, k = op["params"], op["kind"]
        s = st.get(op["id"], {})
        dv, how = 0.0, ""
        if k == "l_bracket":
            base_thick = p["thick"]
            dv = (p["arm"] * p["thick"] + (p["wall"] - p["thick"]) * p["thick"]) * p["width"]
            how = "(arm·t + (wall−t)·t)·width"
        elif k in ("plate", "box"):
            d = np.array(p["max"]) - np.array(p["min"])
            base_thick = d[2]
            dv = float(np.prod(d))
            how = "Δx·Δy·Δz"
        elif k in ("boss", "pin"):
            dv = math.pi * p["r"] ** 2 * p["h"]
            how = "πr²h above the material"
        elif k == "through_hole":
            z0, z1 = span_from(s.get("note"), (0, base_thick or 0))
            dv = -math.pi * p["r"] ** 2 * (z1 - z0)
            how = f"−πr²·span ({z1 - z0:g} mm)"
        elif k == "hole_along":
            dv = -math.pi * p["r"] ** 2 * (base_thick or 0)
            how = "−πr²·wall thickness"
        elif k == "chamfer":
            dv = -0.5 * p["leg"] ** 2 * p["length"]
            how = "−½·leg²·length"
        elif k == "slot":
            dv = -(p["length"] * 2 * p["r"] + math.pi * p["r"] ** 2) * (base_thick or 0)
            how = "−(L·2r + πr²)·t"
        rows.append(dict(op=op["id"], kind=k, dv=dv, how=how, status=s.get("status", "not_run")))
    return rows


# --------------------------------------------------------------------------- realization
def winding(T, p):
    """Generalized winding number of a closed triangle surface at p (Van Oosterom-Strackee).
    1 inside material, 0 outside, independent of how the faces were meshed."""
    a, b, c = T[:, 0] - p, T[:, 1] - p, T[:, 2] - p
    la, lb, lc = (np.linalg.norm(x, axis=1) for x in (a, b, c))
    num = np.einsum("ij,ij->i", a, np.cross(b, c))
    den = la * lb * lc + np.einsum("ij,ij->i", a, b) * lc + np.einsum("ij,ij->i", b, c) * la + np.einsum("ij,ij->i", c, a) * lb
    return float((2 * np.arctan2(num, den)).sum() / (4 * np.pi))


def realization(ops, steps, Tall):
    """Probe one point inside every feature's intended region: is the feature really there?"""
    st = {s["op"]: s for s in steps}
    base_t = None
    rows = []
    for op in ops:
        p, k, s = op["params"], op["kind"], st.get(op["id"], {})
        probe, want = None, None
        if k == "l_bracket":
            base_t = p["thick"]
            probe, want = (p["arm"] / 2, p["width"] / 2, p["thick"] / 2), 1
        elif k in ("plate", "box"):
            base_t = p["max"][2] - p["min"][2]
            probe, want = tuple((np.array(p["min"]) + np.array(p["max"])) / 2), 1
        elif k in ("boss", "pin"):
            m = re.search(r"at z=([\-\d.]+)", s.get("note", ""))
            z = float(m.group(1)) if m else base_t
            probe, want = (p["cx"], p["cy"], z + p["h"] / 2), 1
        elif k == "through_hole":
            z0, z1 = span_from(s.get("note"), (0, base_t))
            probe, want = (p["cx"], p["cy"], (z0 + z1) / 2), 0
        elif k == "hole_along":
            o, a = np.array(p["origin"], float), np.array(p["axis"], float)
            a /= np.linalg.norm(a)
            probe, want = tuple(o + a * p["depth"] / 2), 0
        elif k == "slot":
            probe, want = (p["cx"], p["cy"], (base_t or 0) / 2), 0
        elif k == "chamfer":
            n = np.array(p["nose"], float) + (np.array(p["u_in"]) + np.array(p["v_in"])) * p["leg"] * 0.2
            probe, want = tuple(n), 0
        if probe is None:
            continue
        w = winding(Tall, np.array(probe, float))
        got = int(round(w))
        rows.append(dict(op=op["id"], kind=k, probe=[round(float(x), 3) for x in probe], want=want, winding=round(w, 4),
                         realized=got == want, reported=s.get("status", "not_run")))
    return rows


def volume_hypotheses(ops, steps, iv, measured):
    """Which story about the kernel explains the measured volume?"""
    st = {s["op"]: s for s in steps}
    H = []
    rep = sum(r["dv"] for r in iv if r["status"] == "pass")
    H.append(dict(id="as-reported", story="every op the kernel called pass did exactly what the tape says", volume=rep))
    for r in iv:
        if r["status"] == "pass" and r["kind"] not in ("l_bracket", "plate", "box"):
            H.append(dict(id=f"silent-{r['op']}", story=f"{r['op']} reported pass but changed nothing", volume=rep - r["dv"]))
    # De Morgan dual: the base solid is inside-out, so every later boolean runs as its dual.
    base = next((r for r in iv if r["kind"] in ("l_bracket", "plate", "box")), None)
    if base:
        v = base["dv"]
        thick = None
        for op in ops:
            if op["kind"] == "l_bracket":
                thick = op["params"]["thick"]
            elif op["kind"] in ("plate", "box"):
                thick = op["params"]["max"][2] - op["params"]["min"][2]
        for op in ops:
            p, k, s = op["params"], op["kind"], st.get(op["id"], {})
            if s.get("status") != "pass" or k in ("l_bracket", "plate", "box"):
                continue
            ov = s.get("overshoot") or 0.0
            if k in ("boss", "pin"):
                v -= math.pi * p["r"] ** 2 * p.get("sink", 0.5)  # union -> difference: only the sunk overlap goes
            elif k == "through_hole":
                v += math.pi * p["r"] ** 2 * 2 * ov  # difference -> union: tool outside the part is added
            elif k == "hole_along":
                v += math.pi * p["r"] ** 2 * (p["depth"] + 2 * ov - thick)
        H.append(dict(id="dual-base-inverted", story="the base solid is inside-out, so every union ran as a difference and every cut as a union (De Morgan)", volume=v))
    for h in H:
        h["residual"] = measured - h["volume"]
    best = min(H, key=lambda h: abs(h["residual"]))
    return H, best


def surface_samples(g, step):
    """Points covering a face's triangles at spacing <= step (barycentric lattice)."""
    out = [g["P"]]
    P, T = g["P"], g["T"]
    for t in T:
        a, b, c = P[t[0]], P[t[1]], P[t[2]]
        n = int(np.ceil(max(np.linalg.norm(b - a), np.linalg.norm(c - b), np.linalg.norm(a - c)) / step))
        if n <= 1:
            continue
        i, j = np.meshgrid(np.arange(n + 1), np.arange(n + 1), indexing="ij")
        m = (i + j) <= n
        u, v = i[m] / n, j[m] / n
        out.append(a + np.outer(u, b - a) + np.outer(v, c - a))
    return np.vstack(out)


# --------------------------------------------------------------------------- face queries
def resolve(q, faces, G, opidx):
    """A face query against the as-built solid -> (indices, status, detail)."""
    cand = list(range(len(faces)))
    if "op" in q:
        ops = q["op"] if isinstance(q["op"], list) else [q["op"]]
        idx = {opidx.get(o) for o in ops}
        cand = [i for i in cand if faces[i]["born"] in idx]
    if q.get("kind") == "plane":
        cand = [i for i in cand if faces[i]["kind"] == "plane"]
    elif q.get("kind") == "curved":
        cand = [i for i in cand if faces[i]["kind"] != "plane"]
    if "normal" in q:
        n = np.array(q["normal"], float)
        cand = [i for i in cand if G[i]["n"] @ n > 0.999]
        if cand and q.get("extreme"):
            offs = [G[i]["n"] @ G[i]["cen"] for i in cand]
            best = max(offs) if q["extreme"] == "max" else min(offs)
            cand = [i for i, o in zip(cand, offs) if abs(o - best) < 1e-3]
    if not cand:
        return [], "missing", "no face in the as-built solid satisfies the query"
    if "expect" in q and "normal" in q:
        n = np.array(q["normal"], float)
        got = float(G[cand[0]]["cen"] @ n)
        if abs(abs(got) - abs(q["expect"])) > 0.01:
            # intent-guided rebinding: same filters, any face sitting where intent says
            pool = [i for i in range(len(faces)) if G[i]["n"] @ n > 0.999
                    and (q.get("kind") != "plane" or faces[i]["kind"] == "plane")
                    and ("op" not in q or faces[i]["born"] in {opidx.get(o) for o in (q["op"] if isinstance(q["op"], list) else [q["op"]])})
                    and abs(abs(float(G[i]["cen"] @ n)) - abs(q["expect"])) <= 0.01]
            if pool:
                return pool, "rebound", (f"topological pick landed at {abs(got):.3f} (not {q['expect']:g}); "
                                         f"intent offset found {len(pool)} face(s) at {q['expect']:g}")
            return cand, "misbound", f"resolved to a face at {abs(got):.3f}, intent says {q['expect']:.3f}; no face sits at the intended offset"
    return cand, "bound", f"{len(cand)} face(s)"


# --------------------------------------------------------------------------- holes
def hole_features(ops, steps, faces, G, opidx):
    st = {s["op"]: s for s in steps}
    out = []
    for op in ops:
        if op["kind"] not in ("through_hole", "hole_along", "slot"):
            continue
        p = op["params"]
        walls = [i for i, f in enumerate(faces) if f["born"] == opidx[op["id"]] and f["kind"] != "plane"]
        if op["kind"] == "through_hole":
            axis, origin = np.array([0, 0, 1.0]), np.array([p["cx"], p["cy"], 0.0])
        elif op["kind"] == "hole_along":
            axis, origin = np.array(p["axis"], float), np.array(p["origin"], float)
            axis /= np.linalg.norm(axis)
        else:
            axis, origin = np.array([0, 0, 1.0]), np.array([p["cx"], p["cy"], 0.0])
        rec = dict(op=op["id"], kind=op["kind"], status=st.get(op["id"], {}).get("status"), r=p.get("r"),
                   d=2 * p.get("r", 0), axis=axis.tolist(), origin=origin.tolist(), faces=walls)
        if walls and op["kind"] != "slot":
            V = np.vstack([G[i]["P"] for i in walls])
            rel = V - origin
            radial = rel - np.outer(rel @ axis, axis)
            rr = np.linalg.norm(radial, axis=1)
            t = rel @ axis
            rec.update(r_mean=float(rr.mean()), r_min=float(rr.min()), r_max=float(rr.max()),
                       depth=float(t.max() - t.min()), z0=float(t.min()), z1=float(t.max()))
        out.append(rec)
    return out


# --------------------------------------------------------------------------- shop
def nearest(series, x):
    return min(series, key=lambda s: abs(s - x))


def drill_chart(holes):
    rows = []
    for h in holes:
        if h["kind"] == "slot" or "r_mean" not in h:
            rows.append(dict(op=h["op"], kind=h["kind"], d=h["d"], built=False))
            continue
        d = h["d"]
        drill = nearest(SHOP["drill_series_mm"], d)
        clr = [(m, cls, v) for m, vs in SHOP["iso273"].items() for cls, v in zip(("fine", "medium", "coarse"), vs)]
        best = min(clr, key=lambda c: abs(c[2] - d))
        tap = min(SHOP["tap_drill"].items(), key=lambda kv: abs(kv[1] - d))
        rows.append(dict(op=h["op"], kind=h["kind"], d=d, built=True, measured_d=2 * h["r_mean"],
                         chord_dev=2 * (h["r_max"] - h["r_min"]), depth=h["depth"], axis=h["axis"],
                         origin=h["origin"], drill=drill, drill_exact=abs(drill - d) < 1e-9,
                         iso273=f"{best[0]} {best[1]} ({best[2]})", iso273_dev=best[2] - d,
                         tap=f"{tap[0]} tap drill {tap[1]}", tap_dev=tap[1] - d,
                         ld=h["depth"] / d))
    return rows


def approach(axis):
    a = np.array(axis)
    i = int(np.argmax(np.abs(a)))
    return "XYZ"[i]


def process_plan(ops, holes, mp, bbox, faces_area_cm2):
    allow = np.array(SHOP["stock_allow_mm"])
    stock = (bbox[1] - bbox[0]) + 2 * allow
    stock_vol = float(np.prod(stock))
    removal = stock_vol - mp["volume"]
    rho = MAT["density_g_mm3"]
    stock_kg = stock_vol * rho / 1000
    setups = {"+Z": ["face top", "rough + finish profile"], "-Z": ["face underside (datum A)"]}
    feat_min = {}
    for op in ops:
        k = op["kind"]
        if k in ("boss", "pin"):
            setups["+Z"].append(f"mill boss {op['id']}")
            feat_min[op["id"]] = 2 * math.pi * op["params"]["r"] * op["params"]["h"] / 100 * SHOP["finish_min_per_cm2"] * 6 + 0.6
        if k == "chamfer":
            setups["+Z"].append(f"chamfer {op['id']} (45° spot/chamfer mill)")
            feat_min[op["id"]] = op["params"]["length"] / SHOP["drill_feed_mm_min"] + SHOP["tool_change_min"]
        if k == "slot":
            setups["+Z"].append(f"slot {op['id']} (Ø{2*op['params']['r']:g} end mill)")
            feat_min[op["id"]] = 1.2
    for h in holes:
        if h["kind"] == "slot":
            continue
        dirn = ("+" if np.array(h["axis"]).sum() >= 0 else "-") + approach(h["axis"])
        if dirn == "+Z" or dirn == "-Z":
            dirn = "+Z"
        setups.setdefault(dirn, []).append(f"drill Ø{h['d']:g} {h['op']}")
        depth = h.get("depth", 10)
        feat_min[h["op"]] = (depth + 3) / SHOP["drill_feed_mm_min"] * 2 + SHOP["tool_change_min"]
    rough = removal / 1000 / SHOP["mrr_rough_cm3_min"]
    finish = faces_area_cm2 * SHOP["finish_min_per_cm2"]
    n_set = len(setups)
    cycle = rough + finish + sum(feat_min.values()) + n_set * SHOP["load_unload_min"] + SHOP["deburr_min"]
    rate = SHOP["rate_usd_h"] / 60
    mat_usd = stock_kg * SHOP["material_usd_kg"]
    curve = []
    for q in SHOP["quantities"]:
        setup_share = n_set * SHOP["setup_min"] / q
        cmm = SHOP["cmm_first_article_min"] / q + SHOP["cmm_min"] * SHOP["cmm_sample_rate"]
        unit = (setup_share + cycle + cmm) * rate + mat_usd
        curve.append(dict(q=q, unit_usd=round(unit, 2), setup_usd=round(setup_share * rate, 2),
                          cycle_usd=round(cycle * rate, 2), cmm_usd=round(cmm * rate, 2), material_usd=round(mat_usd, 2)))
    # feature price tags: marginal minutes, plus a setup share if the feature alone opens a setup
    tags = []
    for op in ops:
        m = feat_min.get(op["id"], 0.0)
        own = [d for d, items in setups.items() if any(op["id"] in it for it in items) and len(items) == 1]
        tags.append(dict(op=op["id"], kind=op["kind"], cycle_min=round(m, 3), opens_setup=own[0] if own else None,
                         usd_at_q10=round((m + (SHOP["setup_min"] / 10 + SHOP["load_unload_min"] if own else 0)) * rate, 2),
                         usd_at_q1000=round((m + (SHOP["setup_min"] / 1000 + SHOP["load_unload_min"] if own else 0)) * rate, 2)))
    return dict(stock_mm=stock.tolist(), stock_vol=stock_vol, removal_mm3=removal, buy_to_fly=stock_vol / mp["volume"],
                stock_kg=stock_kg, material_usd=mat_usd, setups=setups, n_setups=n_set, rough_min=rough,
                finish_min=finish, cycle_min=cycle, curve=curve, tags=tags,
                co2_kg=stock_kg * SHOP["co2_kg_per_kg_al"], chips_kg=removal * rho / 1000)


# --------------------------------------------------------------------------- DFM on voxels
def dfm(occ, lo, h, holes, mp):
    checks = []
    for H in holes:
        if "r_mean" not in H:
            checks.append(dict(id=f"dfm.built.{H['op']}", status="fail", sev="error",
                               msg=f"{H['op']} ({H['kind']}) did not build: no wall faces in the as-built solid"))
            continue
        ax = approach(H["axis"])
        i = "XYZ".index(ax)
        mid = np.array(H["origin"]) + np.array(H["axis"]) * (H["z0"] + H["z1"]) / 2
        k = int(np.clip((mid[i] - lo[i]) / h, 0, occ.shape[i] - 1))
        sl = np.take(occ, k, axis=i).copy()
        others = [j for j in range(3) if j != i]
        cy, cz = (mid[others[0]] - lo[others[0]]) / h - 0.5, (mid[others[1]] - lo[others[1]]) / h - 0.5
        yy, zz = np.meshgrid(np.arange(sl.shape[0]), np.arange(sl.shape[1]), indexing="ij")
        dist_axis = np.hypot(yy - cy, zz - cz) * h
        sl[dist_axis <= H["r"] + 0.75 * h] = True  # fill the hole itself
        void = ~np.pad(sl, 1, constant_values=False)
        d = ndimage.distance_transform_edt(~void)[1:-1, 1:-1] * h
        edge = float(np.hypot(*(np.argwhere(void[1:-1, 1:-1]) - [cy, cz]).T).min() * h) if void[1:-1, 1:-1].any() else float(min(cy, cz, sl.shape[0] - cy, sl.shape[1] - cz) * h + h / 2)
        ratio = edge / H["d"]
        checks.append(dict(id=f"dfm.edge.{H['op']}", status="pass" if ratio >= 1.5 else "warn", sev="warning",
                           value=round(edge, 2), msg=f"{H['op']}: centre-to-edge {edge:.1f} mm = {ratio:.1f}·d (rule ≥ 1.5·d, ±{h/2:g} mm voxel)"))
        checks.append(dict(id=f"dfm.ld.{H['op']}", status="pass" if H["depth"] / H["d"] <= 5 else "warn", sev="warning",
                           value=round(H["depth"] / H["d"], 2), msg=f"{H['op']}: depth/d = {H['depth']/H['d']:.2f} (jobber drill, no peck needed ≤ 5)"))
    built = [H for H in holes if "r_mean" in H]
    for a in range(len(built)):
        for b in range(a + 1, len(built)):
            A, B = built[a], built[b]
            if approach(A["axis"]) != approach(B["axis"]):
                continue
            c = np.linalg.norm(np.array(A["origin"]) - np.array(B["origin"]))
            lig = c - A["r"] - B["r"]
            checks.append(dict(id=f"dfm.ligament.{A['op']}.{B['op']}", status="pass" if lig >= max(A["d"], B["d"]) else "warn",
                               sev="warning", value=round(lig, 2), msg=f"ligament {A['op']}↔{B['op']} = {lig:.2f} mm (rule ≥ d)"))
    # thinnest section from the medial ridge of the distance field
    edt = ndimage.distance_transform_edt(np.pad(occ, 1)) [1:-1, 1:-1, 1:-1]
    ridge = (edt == ndimage.maximum_filter(edt, size=3)) & occ & (edt > 0)
    thin = float(2 * edt[ridge].min() * h) if ridge.any() else None
    checks.append(dict(id="dfm.min-section", status="pass" if thin and thin >= 1.0 else "warn", sev="warning", value=thin,
                       msg=f"thinnest section ≈ {thin:.1f} mm from the voxel medial ridge (rule ≥ 1.0 mm for 6061)"))
    return checks


# --------------------------------------------------------------------------- the analysis
def analyse(name, spec):
    t0 = time.time()
    run_dir = ROOT / "runs" / name
    fj = json.loads((run_dir / "faces.json").read_text())
    rj = json.loads((run_dir / "run.json").read_text())
    ops, title, tape_xml = parse_tape(ROOT / spec["tape"])
    faces = fj["faces"]
    G = [face_geom(f) for f in faces]
    opidx = {t["op"]: t["i"] for t in fj["timeline"]}
    idxop = {t["i"]: t["op"] for t in fj["timeline"]}
    steps = rj["steps"]
    claims = []
    flipped, conflicts, n_edges = orient_faces(G)
    if len(flipped) == len(faces):
        odet = (f"Every one of the {len(faces)} faces was flipped: the kernel's flags are mutually consistent but point INWARD. "
                "The solid is inside-out, so the kernel's booleans classify its complement (see the realization probes).")
        ost = "fail"
    elif flipped:
        odet = f"{len(flipped)} of {len(faces)} faces disagreed with their neighbours (Closed but not Oriented); repaired per face."
        ost = "fail"
    else:
        odet = "Kernel orientation flags already consistent and outward."
        ost = "pass"
    claims.append(claim("face-orientation", ost if conflicts == 0 else "fail", "C", len(flipped), "faces flipped", 0, None,
                        f"{n_edges} shared edges checked, {conflicts} parity conflicts. " + odet))
    for i in flipped:
        faces[i]["flipped"] = True

    # ---- mass properties and the mass ledger
    mp = mass_props(G)
    iv = intent_volumes(ops, steps)
    v_intent = sum(r["dv"] for r in iv)
    v_reported = sum(r["dv"] for r in iv if r["status"] == "pass")
    deficit = v_reported - mp["volume"]
    ledger = []
    for r in iv:
        frac = deficit / r["dv"] if r["dv"] and r["status"] == "pass" else None
        ledger.append(dict(r, explains=frac))
    culprit = None
    if abs(deficit) > 1.0:
        best = min((r for r in ledger if r["explains"]), key=lambda r: abs(r["explains"] - 1), default=None)
        if best and abs(best["explains"] - 1) < 0.05:
            culprit = best["op"]
    rel = (mp["volume"] - v_reported) / v_reported
    claims.append(claim("volume-vs-reported-ops", "pass" if abs(rel) < 1e-3 else "fail", "C", round(mp["volume"], 3), "mm^3",
                        round(v_reported, 3), round(abs(v_reported) * 1e-3, 3),
                        f"divergence theorem over per-face oriented triangles vs closed-form sum of ops the kernel reported as pass. "
                        + (f"Deficit {deficit:.1f} mm³ = {ledger[[r['op'] for r in ledger].index(culprit)]['explains']:.3f}× the intended volume of {culprit}: that op reported pass and did not happen." if culprit else "")))
    bbox = np.array([np.min([g["lo"] for g in G], 0), np.max([g["hi"] for g in G], 0)])
    Tall = np.vstack([g["P"][g["T"]] for g in G])
    real = realization(ops, steps, Tall)
    for r in real:
        claims.append(claim(f"realized:{r['op']}", "pass" if r["realized"] else "fail", "C", r["winding"], "winding number", r["want"], 0.01,
                            f"generalized winding number at ({', '.join(f'{v:g}' for v in r['probe'])}) inside the intended {r['kind']} region: "
                            + ("material, as intended" if r["want"] == 1 and r["realized"] else
                               "void, as intended" if r["realized"] else
                               ("SOLID where the tape cut: the feature is a plug, not a hole" if r["want"] == 0 else "VOID where the tape added material"))
                            + f" (kernel reported {r['reported']})", instrument="winding number (Van Oosterom-Strackee)"))
    hyps, best_h = volume_hypotheses(ops, steps, iv, mp["volume"])
    claims.append(claim("volume-hypothesis", "pass" if best_h["id"] == "as-reported" and abs(best_h["residual"]) < 1 else "fail", "C",
                        round(best_h["residual"], 4), "mm^3 residual", 0, 1.0,
                        f"of {len(hyps)} stories about the kernel, '{best_h['id']}' explains the measured volume to {best_h['residual']:+.3f} mm³: {best_h['story']}"))
    realized = {r["op"]: r["realized"] for r in real}

    # ---- features
    holes = hole_features(ops, steps, faces, G, opidx)
    for H in holes:
        if "r_mean" in H:
            dev = abs(H["r_mean"] - H["r"]) / H["r"]
            claims.append(claim(f"bore-radius:{H['op']}", "pass" if dev < 5e-3 else "fail", "C", round(H["r_mean"], 4), "mm",
                                H["r"], round(H["r"] * 5e-3, 4), f"mean distance of {len(H['faces'])} wall faces' vertices to the intended axis; chordal spread {H['r_max']-H['r_min']:.4f} mm"))

    # ---- datums, PMI, references (the thread)
    refs = []
    datums = {}
    for k, q in spec["datums"].items():
        idx, stt, det = resolve(q, faces, G, opidx)
        datums[k] = dict(q, faces=idx, status=stt, detail=det)
        refs.append(dict(ref=f"datum {k}", kind="datum", consumer="PMI / CMM", faces=idx, status=stt, detail=det))
    pmi = []
    for p in spec["pmi"]:
        if "query" in p:
            idx, stt, det = resolve(p["query"], faces, G, opidx)
        else:
            H = next((h for h in holes if h["op"] == p["feature"]), None)
            idx = H["faces"] if H else []
            stt = "bound" if idx else "missing"
            det = f"{len(idx)} wall face(s) born at {p['feature']}" if idx else f"{p['feature']} has no faces in the as-built solid"
            if idx and not realized.get(p["feature"], True):
                stt, det = "phantom", f"{len(idx)} faces exist but the probe finds solid material: {p['feature']} is not a hole"
        meas = None
        if p["type"] == "size" and idx:
            H = next((h for h in holes if h["op"] == p["feature"]), None)
            if H and "r_mean" in H:
                meas = 2 * H["r_mean"]
        if p["type"] == "flatness" and idx and stt in ("bound", "rebound"):
            meas = G[idx[0]]["flat_dev"]
        pmi.append(dict(p, faces=idx, status=stt, detail=det, measured=meas))
        refs.append(dict(ref=f"{p['id']} {p['text']}", kind="pmi", consumer="drawing / CMM", faces=idx, status=stt, detail=det))
    for H in holes:
        refs.append(dict(ref=f"CAM drill {H['op']}" if H["kind"] != "slot" else f"CAM slot {H['op']}", kind="cam",
                         consumer="CAM / traveler", faces=H["faces"],
                         status=("phantom" if H["faces"] and not realized.get(H["op"], True) else "bound" if H["faces"] else "missing"),
                         detail=(f"{len(H['faces'])} wall face(s) around solid material: drilling here cuts a plug the model says is air"
                                 if H["faces"] and not realized.get(H["op"], True) else f"{len(H['faces'])} wall face(s)")))

    # ---- FEA
    lc = spec["loadcase"]
    tri_all = np.vstack([g["P"][g["T"]] for g in G])
    h = lc["h_mm"]
    occ, lo, nvox = fea.voxelize(tri_all, h)
    fix_idx, fix_st, fix_det = ([], "missing", "")
    fixq = lc["fixed"]
    fix_idx, fix_st, fix_det = resolve(fixq, faces, G, opidx)
    refs.append(dict(ref=f"{lc['id']} support: {fixq['label']}", kind="cae", consumer="FEA", faces=fix_idx, status=fix_st, detail=fix_det))
    ld_idx, ld_st, ld_det = resolve(lc["load"], faces, G, opidx)
    refs.append(dict(ref=f"{lc['id']} load: {lc['load']['label']}", kind="cae", consumer="FEA", faces=ld_idx, status=ld_st, detail=ld_det))
    used_load = lc["load"]["label"]
    cae_refusal = None
    if ld_st not in ("bound", "rebound"):
        cae_refusal = dict(code="CAE_TARGET_" + ld_st.upper(), msg=f"load '{lc['load']['label']}' is {ld_st}: {ld_det}. "
                           "Solving it anyway would put the load on the wrong surface and report a stress for a part nobody designed.")
        if "fallback_load" in lc:
            ld_idx, ld_st2, ld_det2 = resolve(lc["fallback_load"], faces, G, opidx)
            used_load = lc["fallback_load"]["label"] + " (declared fallback)"
            refs.append(dict(ref=f"{lc['id']} fallback load: {lc['fallback_load']['label']}", kind="cae", consumer="FEA",
                             faces=ld_idx, status=ld_st2, detail=ld_det2))

    def near(idx):
        pts = np.vstack([surface_samples(G[i], 0.4 * h) for i in idx])
        tree = cKDTree(pts)
        return lambda X: tree.query(X, distance_upper_bound=0.9 * h)[0] < np.inf

    cal = fea.calibrate(h, MAT["E_MPa"], MAT["nu"])
    res = fea.solve(occ, lo, h, MAT["E_MPa"], MAT["nu"], near(fix_idx), near(ld_idx), lc["force_N"], lc["direction"])
    ecen = lo + (res["el"] + 0.5) * h
    etree = cKDTree(ecen)
    ntree = cKDTree(res["nodes"])
    vm_face, u_face, face_stats = [], [], []
    for i, g in enumerate(G):
        _, ei = etree.query(g["P"])
        _, ni = ntree.query(g["P"])
        vm = res["vm"][ei]
        vm_face.append(vm)
        u_face.append(res["U"][ni])
        face_stats.append(dict(vm_max=float(vm.max()), vm_mean=float(vm.mean())))
    allvm = np.concatenate(vm_face)
    p995 = float(np.percentile(res["vm"], 99.5))
    vmax = float(res["vm"].max())
    umax = float(np.linalg.norm(res["U"], axis=1).max())
    # stress ancestry: hottest 1 % of surface samples, attributed to the op that bore their face
    thr = np.percentile(allvm, 99)
    anc = {}
    for i, vm in enumerate(vm_face):
        hot = (vm >= thr).sum()
        if hot:
            op = idxop.get(faces[i]["born"], "?")
            anc[op] = anc.get(op, 0) + int(hot)
    tot = sum(anc.values()) or 1
    ancestry = sorted(({"op": k, "share": v / tot} for k, v in anc.items()), key=lambda r: -r["share"])
    hd = lc.get("hand")
    hand = None
    if hd:
        I = hd["b_mm"] * hd["t_mm"] ** 3 / 12
        sig = lc["force_N"] * hd["lever_mm"] * (hd["t_mm"] / 2) / I
        dfl = lc["force_N"] * hd["lever_mm"] ** 3 / (3 * MAT["E_MPa"] * I)
        hand = dict(hd, I=I, sigma=sig, deflection=dfl, ratio_sigma=p995 / sig, ratio_u=umax / dfl)
    design = max(p995, hand["sigma"] if hand else 0)
    sf = MAT["yield_MPa"] / design
    claims.append(claim("fea-calibration", "pass" if abs(cal["ratio"] - 1) < 0.1 else "fail", "C", round(cal["ratio"], 4), "FE/Timoshenko",
                        1.0, 0.1, f"{cal['L']:g}×{cal['b']:g}×{cal['t']:g} cantilever, {cal['n_el']} hex8 at h={h:g}: tip {cal['tip_fe']:.4f} vs {cal['tip_timo']:.4f} mm"))
    claims.append(claim("fea-equilibrium", "pass" if abs(res["reaction"] + lc["force_N"] * np.array(lc["direction"])[2]) < 1e-3 * lc["force_N"] else "fail",
                        "C", round(res["reaction"], 4), "N", -lc["force_N"] * np.array(lc["direction"])[2], 1e-3 * lc["force_N"],
                        "sum of support reactions (z) must cancel the applied load"))
    claims.append(claim("safety-factor", "pass" if sf >= 2 else "fail", "L", round(sf, 2), "×", 2.0, None,
                        f"yield {MAT['yield_MPa']} MPa / design stress {design:.1f} MPa = max(FE p99.5 {p995:.1f}, hand {hand['sigma'] if hand else 0:.1f}). "
                        f"Singular peak {vmax:.0f} MPa at a re-entrant voxel corner is reported, not designed to. L: voxel FE + beam theory, not a certified analysis"))
    if hand:
        claims.append(claim("fea-vs-hand", "pass" if 0.5 < hand["ratio_u"] < 1.6 else "fail", "L", round(hand["ratio_u"], 3), "FE/hand deflection", 1.0, 0.6,
                            f"{hand['model']}: hand δ {hand['deflection']:.3f} mm, σ {hand['sigma']:.1f} MPa; FE δmax {umax:.3f} mm, σp99.5 {p995:.1f} MPa"))
    if cae_refusal:
        claims.append(claim("cae-load-binding", "fail", "C", None, None, None, None, cae_refusal["msg"]))

    # ---- shop
    area_cm2 = mp["area"] / 100
    plan = process_plan(ops, holes, mp, bbox, area_cm2)
    chart = drill_chart(holes)
    for r in chart:
        r["realized"] = realized.get(r["op"])
    checks = dfm(occ, lo, h, holes, mp)
    for r in real:
        if r["kind"] in ("through_hole", "hole_along", "slot", "chamfer") and not r["realized"]:
            checks.insert(0, dict(id=f"dfm.realized.{r['op']}", status="fail", sev="error", value=r["winding"],
                                  msg=f"{r['op']}: winding {r['winding']:+.2f} at {r['probe']} - the model holds material where the drawing says {r['kind'].replace('_',' ')}; CAM from this model cuts air or nothing"))
    inspect = []
    for p in pmi:
        pts = {"size": 16, "position": 16, "flatness": 9}.get(p["type"], 6)
        gauge = (f"pin gauge GO Ø{p['nominal'] - p['minus']:.2f} / NOGO Ø{p['nominal'] + p['plus']:.2f}" if p["type"] == "size" and p["feature"] in [h["op"] for h in holes]
                 else "CMM" if p["type"] != "flatness" else "CMM 3x3 grid / surface plate + indicator")
        inspect.append(dict(id=p["id"], text=p["text"], points=pts, gauge=gauge, status=p["status"],
                            minutes=round(pts * 0.08 + 0.5, 2)))
    fast = spec["fastener"]
    ff = []
    for hop in fast["holes"]:
        P = next((p for p in spec["pmi"] if p["feature"] == hop and p["type"] == "size"), None)
        Q = next((p for p in spec["pmi"] if p["feature"] == hop and p["type"] == "position"), None)
        if P and Q:
            T = P["nominal"] - P["minus"] - fast["d"]
            ff.append(dict(hole=hop, H_mmc=P["nominal"] - P["minus"], F=fast["d"], allowed=T, specified=Q["tol"],
                           bonus_at_lmc=P["plus"] + P["minus"], status="pass" if Q["tol"] <= T else "fail"))
    hs = [x for x in holes if x["op"] in fast["holes"] and "r_mean" in x]
    stack = None
    if len(hs) == 2:
        nom = float(np.linalg.norm(np.array(hs[0]["origin"]) - np.array(hs[1]["origin"])))
        tol = [next(p["tol"] for p in spec["pmi"] if p["feature"] == x["op"] and p["type"] == "position") / 2 for x in hs]
        stack = dict(between=[x["op"] for x in hs], nominal=nom, worst=sum(tol), rss=math.sqrt(sum(t * t for t in tol)),
                     contributors=[dict(op=x["op"], radial=t) for x, t in zip(hs, tol)])

    # ---- thread, blast radius, fragility
    for r in refs:
        r["ops"] = sorted({idxop.get(faces[i]["born"]) for i in r["faces"]} | {idxop.get(t) for i in r["faces"] for t in faces[i]["touched"]})
    bound = sum(r["status"] == "bound" for r in refs)
    rebound = sum(r["status"] == "rebound" for r in refs)
    thread = dict(total=len(refs), bound=bound, missing=sum(r["status"] == "missing" for r in refs),
                  phantom=sum(r["status"] == "phantom" for r in refs), rebound=rebound,
                  misbound=sum(r["status"] == "misbound" for r in refs), index=(bound + 0.5 * rebound) / len(refs))
    blast = []
    for op in ops:
        hits = [r["ref"] for r in refs if op["id"] in r["ops"]]
        nf = sum(1 for f in faces if idxop.get(f["born"]) == op["id"])
        nt = sum(1 for f in faces if opidx[op["id"]] in f["touched"])
        blast.append(dict(op=op["id"], kind=op["kind"], faces_born=nf, faces_touched=nt, refs=hits))
    ov_ladder = [0.05, 0.1, 0.25, 0.5, 1.0]
    tol_ladder = [1e-4, 2e-4, 5e-4, 1e-3, 2e-3, 5e-3]
    frag = []
    for s in steps:
        if s["status"] != "pass":
            fr = 1.0
        elif s["overshoot"] is None:
            fr = 0.0
        else:
            oi = min(range(len(ov_ladder)), key=lambda i: abs(ov_ladder[i] - s["overshoot"]))
            ti = min(range(len(tol_ladder)), key=lambda i: abs(math.log(tol_ladder[i]) - math.log(s["tolerance"])))
            fr = 0.15 + 0.85 * (oi / (len(ov_ladder) - 1) * 0.7 + ti / (len(tol_ladder) - 1) * 0.3)
        frag.append(dict(op=s["op"], status=s["status"], overshoot=s["overshoot"], tolerance=s["tolerance"], ms=s["ms"], fragility=round(fr, 3), note=s["note"]))

    # ---- evidence and readiness
    loom = rj["loom"]["claims"]
    allc = [dict(c, source="x3d-bridge") for c in loom] + [dict(c, source="x3d.cad hub", origin="executed") for c in claims]
    nC = sum(c["grade"] == "C" for c in allc)
    red = [c for c in allc if c["status"] == "fail"]
    ops_ok = sum(s["status"] == "pass" for s in steps) / len(steps)
    dfm_ok = sum(c["status"] == "pass" for c in checks) / max(len(checks), 1)
    comp = [
        dict(k="Kernel gate", w=25, v=0.0 if any(c["status"] == "fail" for c in loom) else 1.0, why="every bridge witness green"),
        dict(k="Thread integrity", w=20, v=thread["index"], why=f"{bound}/{len(refs)} downstream references bound"),
        dict(k="Intent fulfilled", w=10, v=sum(r["realized"] for r in real) / len(real),
             why=f"{sum(r['realized'] for r in real)}/{len(real)} features probed as really there (kernel claimed {sum(s['status']=='pass' for s in steps)}/{len(steps)})"),
        dict(k="Evidence grade", w=15, v=nC / len(allc), why=f"{nC}/{len(allc)} claims at C"),
        dict(k="Manufacturability", w=15, v=dfm_ok, why=f"{sum(c['status']=='pass' for c in checks)}/{len(checks)} DFM checks pass"),
        dict(k="Structural margin", w=15, v=0.0 if cae_refusal else min(1.0, sf / 2), why=("load case unbound" if cae_refusal else f"SF {sf:.2f} vs 2.0")),
    ]
    readiness = sum(c["w"] * c["v"] for c in comp)
    blockers = [c["detail"] or c["witness"] for c in red]

    return dict(
        name=name, title=spec["title"], role=spec["role"], tape_title=title, tape_xml=tape_xml, ops=ops,
        timeline=fj["timeline"], adjacency=fj["adjacency"], edges=fj["edges"], step=fj["step"],
        faces=[dict(i=f["i"], name=f["name"], kind=f["kind"], carrier=f["carrier"], born=f["born"], touched=f["touched"],
                    loops=f["loops"], area=f["area"], flipped=bool(f.get("flipped")), n=G[i]["n"].round(5).tolist(), cen=G[i]["cen"].round(3).tolist(),
                    off=round(G[i]["off"], 4), flat_dev=G[i]["flat_dev"], **face_stats[i]) for i, f in enumerate(faces)],
        mesh=dict(pos=[np.round(g["P"], 3).ravel().tolist() for g in G], tri=[g["T"].ravel().tolist() for g in G],
                  vm=[np.round(v, 1).tolist() for v in vm_face], u=[np.round(u, 5).ravel().tolist() for u in u_face]),
        material=MAT, bbox=bbox.tolist(), mass=mp, ledger=ledger, v_intent=v_intent, v_reported=v_reported, deficit=deficit, culprit=culprit, realization=real, hypotheses=hyps, best_hypothesis=best_h['id'],
        holes=holes, chart=chart, datums=datums, pmi=pmi, refs=refs, thread=thread, blast=blast, fragility=frag,
        fastener=ff, stack=stack, dfm=checks, plan=plan, inspect=inspect,
        cae=dict(loadcase=lc, used_load=used_load, refusal=cae_refusal, calibration=cal, n_el=res["n_el"], n_dof=res["n_dof"],
                 method=res["method"], ms_solve=res["ms_solve"], vm_max=vmax, vm_p995=p995, u_max=umax, sf=sf,
                 reaction=res["reaction"], ancestry=ancestry, hand=hand, design_stress=design, voxels=list(map(int, nvox)), fixed_nodes=res["n_fixed"],
                 load_nodes=res["n_load"]),
        claims=allc, readiness=dict(score=readiness, components=comp, blockers=blockers),
        loss=rj.get("loss_receipt"), wall_ms=rj.get("wall_ms"), triangles=rj.get("triangles"),
        step_sha256=sha256(run_dir / "part.step"), step_bytes=(run_dir / "part.step").stat().st_size,
        tape_sha256=sha256(ROOT / spec["tape"]), ms=round((time.time() - t0) * 1e3),
    )


def site(out, wall):
    """Inline web/* + data into one offline docs/index.html (data as JSON, '<' escaped)."""
    web = ROOT / "web"
    data = dict(specimens=out, wall=wall, crosswalk=json.loads((HERE / "crosswalk.json").read_text()),
                shop=SHOP, built=dict(kernel="monstertruck 0.4.3 via x3d-bridge", numpy=np.__version__))
    blob = json.dumps(data, default=float, separators=(",", ":")).replace("<", "\\u003c")
    html = (web / "index.html").read_text()
    html = html.replace("/*STYLE*/", (web / "style.css").read_text())
    html = html.replace("/*APP*/", (web / "app.js").read_text())
    html = html.replace("/*DATA*/", blob)
    (ROOT / "docs").mkdir(exist_ok=True)
    (ROOT / "docs" / "index.html").write_text(html)
    print(f"docs/index.html {len(html.encode())/1e6:.2f} MB (data {len(blob)/1e6:.2f} MB)")


if __name__ == "__main__":
    import emit
    import ifc_wall
    names = [a for a in sys.argv[1:] if not a.startswith("-")] or list(SPEC["specimens"])
    cache = ROOT / "runs" / "analysis.json"
    out = json.loads(cache.read_text()) if ("--site" in sys.argv and cache.exists()) else {}
    if "--site" not in sys.argv:
        for n in names:
            print(f"== {n}", flush=True)
            A = analyse(n, SPEC["specimens"][n])
            print(f"   volume {A['mass']['volume']:.3f}  best story {A['best_hypothesis']}  thread {A['thread']['index']:.2f}  readiness {A['readiness']['score']:.1f}")
            print(f"   FEA {A['cae']['n_el']} el, SF {A['cae']['sf']:.2f}, umax {A['cae']['u_max']:.4f}, refusal {A['cae']['refusal'] and A['cae']['refusal']['code']}")
            emit.write(A, ROOT / "runs" / n)
            A.pop("tape_xml", None)
            out[n] = A
        cache.write_text(json.dumps(out, default=float))
    wall = ifc_wall.build()
    if (ROOT / "web" / "index.html").exists():
        site(out, wall)
