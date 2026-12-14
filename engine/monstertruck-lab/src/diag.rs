//! # Diagnostics: measure the model, don't trust it
//!
//! Two kinds of measurement live here:
//!
//! * **Topological invariants** on the B-rep — Euler characteristic, genus,
//!   manifoldness, per-shell face counts. These tell you whether the *model* is
//!   sane without tessellating anything.
//! * **Geometric measurement** on the tessellation — volume, surface area,
//!   centre of mass, watertightness of the triangle soup. These tell you
//!   whether the *manufacturable shape* is sane.
//!
//! Rule of thumb: if `V - E + F` on a closed shell does not equal
//! `2 * (1 - genus)`, the topology is broken even if it "looks fine".

use crate::kernel::*;
use monstertruck::meshing::prelude::*;

/// Topological census of one shell.
#[derive(Clone, Copy, Debug, Default)]
pub struct ShellCensus {
    pub faces: usize,
    pub edges_unique: usize,
    pub edges_face_uses: usize,
    pub vertices_unique: usize,
    pub euler: i64,
    pub genus: i64,
    pub is_closed: bool,
    pub is_manifold: bool,
    /// Vertices where the shell pinches to a point (non-manifold vertices).
    /// A boolean that creates a tangential touch produces these, and they are
    /// the usual reason a "closed" solid still fails downstream.
    pub singular_vertices: usize,
}

/// Census a single shell.
///
/// `edges_face_uses` is what `shell.edge_iter()` yields (one per face-use,
/// hence 2× the manifold count); `edges_unique` deduplicates by geometry.
pub fn census(shell: &Shell) -> ShellCensus {
    let faces = shell.len();
    let uses: Vec<Edge> = shell.edge_iter().collect();
    let unique = crate::geom::dedupe_edges(&uses);
    let mut verts = std::collections::HashSet::new();
    for e in &unique {
        for p in [e.absolute_front().point(), e.absolute_back().point()] {
            verts.insert(format!("{:.6},{:.6},{:.6}", p.x, p.y, p.z));
        }
    }
    let euler = verts.len() as i64 - unique.len() as i64 + faces as i64;
    ShellCensus {
        faces,
        edges_unique: unique.len(),
        edges_face_uses: uses.len(),
        vertices_unique: verts.len(),
        euler,
        genus: (2 - euler) / 2,
        singular_vertices: shell.singular_vertices().len(),
        is_closed: matches!(shell.shell_condition(), monstertruck::topology::shell::ShellCondition::Closed | monstertruck::topology::shell::ShellCondition::Oriented),
        is_manifold: uses.len() == unique.len() * 2,
    }
}

/// A short, human-readable census line per shell plus a verdict.
pub fn topological_report(solid: &Solid) -> String {
    let mut out = String::new();
    for (i, sh) in solid.boundaries().iter().enumerate() {
        let c = census(sh);
        out.push_str(&format!(
            "shell {i}: F={:<4} E={:<4} (uses {:<4}) V={:<4} χ={:<3} genus={:<2} singular_V={:<3} closed={} manifold={}\n",
            c.faces, c.edges_unique, c.edges_face_uses, c.vertices_unique, c.euler, c.genus, c.singular_vertices, c.is_closed, c.is_manifold
        ));
        if c.euler % 2 != 0 || c.euler < 2 {
            out.push_str(
                "  note: χ is odd/below 2, so this is NOT a plain sphere. Geometric vertex\n\
                 \x20      dedupe collapses point-coincident (pinched) vertices; trust\n\
                 \x20      singular_V, not χ, to tell you whether the solid is manifold.\n",
            );
        }
    }
    match crate::robust::gate_topology(solid) {
        Ok(()) => out.push_str("verdict: structurally VALID"),
        Err(e) => out.push_str(&format!("verdict: INVALID — {e}")),
    }
    match crate::robust::gate_geometry(solid) {
        Ok(()) => out.push_str(" / carriers exact\n"),
        Err(_) => out.push_str(" / carriers approximate (normal after a boolean)\n"),
    }
    out
}

/// Mass properties computed from a triangulation.
#[derive(Clone, Copy, Debug, Default)]
pub struct MassProps {
    pub triangles: usize,
    pub volume: f64,
    pub area: f64,
    pub com: [f64; 3],
    /// Edge-incidence census of the triangle soup: every directed edge must
    /// appear exactly once and its reverse exactly once for a watertight mesh.
    pub boundary_half_edges: usize,
    pub non_manifold_half_edges: usize,
    /// Distinct positions after welding on a `WELD_QUANTUM` grid.
    pub welded_vertices: usize,
}

/// Grid size for welding tessellation output. Must be well below the smallest
/// feature but well above `TOLERANCE` (1e-6) and the tessellation noise.
pub const WELD_QUANTUM: f64 = 1e-5;

/// Tessellate `solid` at `tol` and measure it.
///
/// The divergence method is used for volume: sum the signed volumes of
/// tetrahedra from the origin to each triangle. It is exact for a closed
/// triangle mesh and *self-correcting for orientation* as long as the mesh is
/// consistently wound — which is precisely why the half-edge census is also
/// reported: a negative volume or a nonzero boundary count means the tessellation
/// (not the B-rep) failed.
pub fn measure(solid: &Solid, tol: f64) -> MassProps {
    let mesh = solid.triangulation(tol).to_polygon();
    measure_mesh(&mesh, (tol * 1e-2).max(WELD_QUANTUM))
}

/// Measure an existing `PolygonMesh`.
///
/// Two subtleties, both of which will silently give you the wrong answer if you
/// ignore them:
///
/// 1. **The tessellator emits one position per face-use** (56 450 verts for
///    56 274 triangles), so vertex indices carry no connectivity. We weld
///    positions on a quantised grid first.
/// 2. **Winding is NOT guaranteed to be consistent after a boolean.** A shell can
///    come back `Closed` (watertight) but not `Oriented`. Signed-tetrahedron
///    volume via the divergence theorem then *adds and subtracts* at random and
///    reports nonsense — measured: a Ø4 hole that removed 73 mm³ was reported as
///    *adding* 1.24 mm³. So we propagate a consistent orientation over the welded
///    mesh (two triangles sharing an edge must traverse it in opposite
///    directions) and flip the whole component outward if the total is negative.
///
/// Only then is `volume` trustworthy. `area` never needed any of this.
pub fn measure_mesh(mesh: &PolygonMesh, weld_quantum: f64) -> MassProps {
    let pos = mesh.positions();

    // ---- 1. weld positions -------------------------------------------------
    let mut weld: std::collections::HashMap<(i64, i64, i64), u32> = std::collections::HashMap::new();
    let mut canon_pos: Vec<Point3> = Vec::new();
    let mut canon = |p: Point3| -> u32 {
        let k = (
            (p.x / weld_quantum).round() as i64,
            (p.y / weld_quantum).round() as i64,
            (p.z / weld_quantum).round() as i64,
        );
        if let Some(&i) = weld.get(&k) {
            return i;
        }
        let i = canon_pos.len() as u32;
        weld.insert(k, i);
        canon_pos.push(p);
        i
    };

    // ---- 2. fan-triangulate into welded index triples ----------------------
    let mut tris: Vec<[u32; 3]> = Vec::new();
    let mut area = 0.0;
    for f in mesh.face_iter() {
        if f.len() < 3 {
            continue;
        }
        for k in 1..f.len() - 1 {
            let (a, b, c) = (pos[f[0].pos], pos[f[k].pos], pos[f[k + 1].pos]);
            area += (b - a).cross(c - a).magnitude() / 2.0;
            let t = [canon(a), canon(b), canon(c)];
            if t[0] != t[1] && t[1] != t[2] && t[2] != t[0] {
                tris.push(t);
            }
        }
    }

    // ---- 3. propagate a consistent orientation -----------------------------
    // edge (lo,hi) -> [(tri index, does the tri traverse lo->hi?)]
    let mut edges: std::collections::HashMap<(u32, u32), Vec<(usize, bool)>> =
        std::collections::HashMap::new();
    for (ti, t) in tris.iter().enumerate() {
        for e in 0..3 {
            let (a, b) = (t[e], t[(e + 1) % 3]);
            let key = if a < b { (a, b) } else { (b, a) };
            edges.entry(key).or_default().push((ti, a < b));
        }
    }
    let mut flip = vec![false; tris.len()];
    let mut seen = vec![false; tris.len()];
    let mut stack: Vec<usize> = Vec::new();
    for seed in 0..tris.len() {
        if seen[seed] {
            continue;
        }
        seen[seed] = true;
        stack.push(seed);
        while let Some(ti) = stack.pop() {
            for e in 0..3 {
                let (a, b) = (tris[ti][e], tris[ti][(e + 1) % 3]);
                let key = if a < b { (a, b) } else { (b, a) };
                let dir_here = a < b;
                let dir_here = if flip[ti] { !dir_here } else { dir_here };
                for &(tj, dir_there) in edges.get(&key).map(|v| v.as_slice()).unwrap_or(&[]) {
                    if tj == ti || seen[tj] {
                        continue;
                    }
                    // neighbours must traverse the shared edge in OPPOSITE senses
                    let must_flip = dir_here == dir_there;
                    flip[tj] = must_flip;
                    seen[tj] = true;
                    stack.push(tj);
                }
            }
        }
    }

    // ---- 4. signed volume, then global outward sign ------------------------
    let mut volume = 0.0;
    let mut com = Vector3::zero();
    for (ti, t) in tris.iter().enumerate() {
        let mut a = canon_pos[t[0] as usize].to_vec();
        let mut b = canon_pos[t[1] as usize].to_vec();
        let mut c = canon_pos[t[2] as usize].to_vec();
        if flip[ti] {
            std::mem::swap(&mut b, &mut c);
        }
        let sv = a.cross(b).dot(c) / 6.0;
        volume += sv;
        com += (a + b + c) * (sv / 4.0);
        let _ = (&mut a, &mut b, &mut c);
    }
    if volume < 0.0 {
        volume = -volume;
        com = -com;
    }

    // ---- 5. half-edge census on the welded, oriented mesh ------------------
    let mut boundary = 0usize;
    let mut nonmanifold = 0usize;
    for (_, v) in &edges {
        if v.len() > 2 {
            nonmanifold += 1;
        }
        if v.len() == 1 {
            boundary += 1;
        }
    }
    let comv = if volume.abs() > 1e-12 { com / volume } else { Vector3::zero() };
    MassProps {
        triangles: tris.len(),
        volume,
        area,
        com: [comv.x, comv.y, comv.z],
        boundary_half_edges: boundary,
        non_manifold_half_edges: nonmanifold,
        welded_vertices: canon_pos.len(),
    }
}

/// One-line summary suitable for a CI log.
pub fn mass_line(label: &str, p: &MassProps) -> String {
    format!(
        "{label:<22} tris={:<6} vol={:>12.3} area={:>12.3} com=({:>7.2},{:>7.2},{:>7.2}) bnd={} nm={}",
        p.triangles, p.volume, p.area, p.com[0], p.com[1], p.com[2], p.boundary_half_edges, p.non_manifold_half_edges
    )
}

/// Convergence study: how the measured volume changes as the tessellation
/// tolerance tightens. A well-behaved part converges monotonically from below
/// (chords cut *inside* a convex surface). This is the cheapest possible
/// sanity check that your analytic surfaces are what you think they are.
pub fn convergence(solid: &Solid, tols: &[f64]) -> Vec<(f64, MassProps)> {
    tols.iter().map(|&t| (t, measure(solid, t))).collect()
}

/// Print a convergence table with relative error against the finest result.
pub fn print_convergence(label: &str, solid: &Solid, tols: &[f64]) {
    let rows = convergence(solid, tols);
    let best = rows.last().map(|(_, p)| p.volume).unwrap_or(0.0);
    println!("convergence: {label}");
    println!("  {:>9}  {:>14}  {:>10}  {:>9}  {:>7}", "tol", "volume", "Δ vs finest", "area", "tris");
    for (tol, p) in &rows {
        let rel = if best.abs() > 1e-12 { (p.volume - best) / best * 1e3 } else { 0.0 };
        println!(
            "  {:>9.1e}  {:>14.3}  {:>9.4}‰  {:>9.3}  {:>7}",
            tol, p.volume, rel, p.area, p.triangles
        );
    }
}

/// Facet-count / triangle-count cost of the export pipeline at a given
/// tolerance. If this explodes, your tolerance is too fine for the surface
/// parameterisation, not for your patience.
pub fn mesh_cost(solid: &Solid, tols: &[f64]) -> Vec<(f64, usize, f64)> {
    tols.iter()
        .map(|&t| {
            let t0 = std::time::Instant::now();
            let m = solid.triangulation(t).to_polygon();
            (t, m.face_iter().count(), t0.elapsed().as_secs_f64() * 1e3)
        })
        .collect()
}

/// How many faces of each *analytic carrier* type a solid has.
///
/// This is the honest audit: it reads the B-rep, never the tessellation, so it
/// cannot be fooled by inconsistent triangle winding. If you cut a cylindrical
/// hole and the cylinder count did not go up, the cut did not happen — no matter
/// what volume the triangle soup reported.
#[derive(Clone, Copy, Debug, Default)]
pub struct CarrierAudit {
    pub planes: usize,
    pub bsplines: usize,
    pub nurbs: usize,
    pub revolutions: usize,
    pub tsplines: usize,
    pub spheres: usize,
    pub tori: usize,
    pub total_faces: usize,
    pub unique_surfaces: usize,
}

impl std::fmt::Display for CarrierAudit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "faces={} unique={} | plane={} rev={} bsp={} nurbs={} tsp={} sphere={} torus={}",
            self.total_faces,
            self.unique_surfaces,
            self.planes,
            self.revolutions,
            self.bsplines,
            self.nurbs,
            self.tsplines,
            self.spheres,
            self.tori
        )
    }
}

/// Count faces by carrier type across every shell. See [`CarrierAudit`].
///
/// `unique_surfaces` hashes the carrier via the kernel's `DeterministicContentHash`
/// so you can tell "12 plane faces on 6 planes" (a box) from "12 plane faces on
/// 12 planes" (a mess).
pub fn audit_carriers(solid: &Solid) -> CarrierAudit {
    use monstertruck::core::DeterministicContentHash;
    use monstertruck::modeling::Surface;
    use std::collections::HashSet;

    let mut a = CarrierAudit::default();
    let mut hashes: HashSet<u64> = HashSet::new();
    for face in solid.face_iter() {
        a.total_faces += 1;
        if let Surface::Plane(_) = face.surface() {
            a.planes += 1;
        }
        match face.surface() {
            Surface::Plane(_) => {}
            Surface::BsplineSurface(_) => a.bsplines += 1,
            Surface::NurbsSurface(_) => a.nurbs += 1,
            Surface::RevolutionSurface(_) => a.revolutions += 1,
            Surface::TsplineSurface(_) => a.tsplines += 1,
            Surface::SphericalSurface(_) => a.spheres += 1,
            Surface::ToroidalSurface(_) => a.tori += 1,
        }
        hashes.insert(face.surface().content_hash64());
    }
    a.unique_surfaces = hashes.len();
    a
}

/// Analytic volume of a regular `n`-gon prism, which is what
/// `primitive::circle(..., n)` + `extrude` actually builds. Use it to state the
/// volume a feature *should* remove or add, then compare with reality.
pub fn ngon_prism_volume(r: f64, n: usize, h: f64) -> f64 {
    0.5 * n as f64 * r * r * (2.0 * std::f64::consts::PI / n as f64).sin() * h
}

/// A before/after volume check for one modelling step.
///
/// **This is the acceptance test that catches silent kernel lies.** A boolean can
/// return `Ok`, a closed, connected, single-shell solid, and still not have done
/// what you asked. Volume is the cheapest independent witness: compare the
/// measured delta with the analytic expectation and refuse anything outside a few
/// percent.
#[derive(Clone, Copy, Debug)]
pub struct VolumeCheck {
    pub label: &'static str,
    pub before: f64,
    pub after: f64,
    pub expected_delta: f64,
    pub measured_delta: f64,
}

impl VolumeCheck {
    pub fn new(label: &'static str, before: f64, after: f64, expected_delta: f64) -> Self {
        Self { label, before, after, expected_delta, measured_delta: after - before }
    }
    /// Relative error against the expectation, or `None` if the expectation is ~0.
    pub fn rel_error(&self) -> Option<f64> {
        if self.expected_delta.abs() < 1e-9 {
            None
        } else {
            Some((self.measured_delta - self.expected_delta) / self.expected_delta)
        }
    }
    pub fn is_plausible(&self, tol_rel: f64) -> bool {
        match self.rel_error() {
            None => self.measured_delta.abs() < 1.0,
            Some(e) => e.abs() <= tol_rel,
        }
    }
}

impl std::fmt::Display for VolumeCheck {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let verdict = if self.is_plausible(0.05) { "ok" } else { "!! WRONG" };
        match self.rel_error() {
            Some(e) => write!(
                f,
                "  {:<28} expected {:+9.2}  measured {:+9.2}  ({:+.1} %)  {verdict}",
                self.label,
                self.expected_delta,
                self.measured_delta,
                e * 100.0
            ),
            None => write!(
                f,
                "  {:<28} expected {:+9.2}  measured {:+9.2}  {verdict}",
                self.label, self.expected_delta, self.measured_delta
            ),
        }
    }
}

/// **Orientation-independent volume by ray parity.**
///
/// Every other volume method in this file trusts the triangle *winding*: the
/// divergence theorem needs consistently outward faces. Measured on
/// monstertruck 0.4.3, boolean output is only `Closed`, not `Oriented`, and even
/// after propagating a consistent orientation over the welded mesh, three
/// witnesses disagreed on the same solid:
///
/// ```text
/// kernel doctest:  unit cube punched by a 4-gon prism, true volume 0.82
///   tessellation + oriented divergence : 0.721
///   STEP loop integration (3rd party)  : 0.592
///   ray parity (this function)         : see measure_check
/// ```
///
/// Ray parity does not care about winding. Cast a ray along +Z at every cell of
/// an `nx × nz` grid over the bounding box, collect every z where the soup is
/// crossed, sort them, and count alternate spans as *inside*. Sum the inside
/// lengths × cell area. Winding becomes irrelevant; only the *set* of crossings
/// matters.
///
/// Cost is `O(rays · triangles)` with a 2-D bucket grid to cull, so a 128² grid
/// on a 50 k-triangle part runs in well under a second.
///
/// This is the number to put in a report. Use [`measure`] for area, topology and
/// speed; use this when the volume has to be right.
pub fn volume_by_rays(solid: &Solid, tess_tol: f64, grid: usize) -> f64 {
    use monstertruck::meshing::prelude::*;
    let mesh = solid.triangulation(tess_tol).to_polygon();
    let pos = mesh.positions();
    let mut tris: Vec<[Point3; 3]> = Vec::new();
    for f in mesh.face_iter() {
        for k in 1..f.len().saturating_sub(1) {
            tris.push([pos[f[0].pos], pos[f[k].pos], pos[f[k + 1].pos]]);
        }
    }
    if tris.is_empty() {
        return 0.0;
    }
    volume_by_rays_tris(&tris, grid)
}

/// Ray-parity volume over a raw triangle list. See [`volume_by_rays`].
pub fn volume_by_rays_tris(tris: &[[Point3; 3]], grid: usize) -> f64 {
    let mut lo = (f64::MAX, f64::MAX, f64::MAX);
    let mut hi = (f64::MIN, f64::MIN, f64::MIN);
    for t in tris {
        for p in t {
            lo = (lo.0.min(p.x), lo.1.min(p.y), lo.2.min(p.z));
            hi = (hi.0.max(p.x), hi.1.max(p.y), hi.2.max(p.z));
        }
    }
    let (w, h) = (hi.0 - lo.0, hi.1 - lo.1);
    if w <= 0.0 || h <= 0.0 {
        return 0.0;
    }
    let cell_area = (w / grid as f64) * (h / grid as f64);

    // 2-D bucket grid: cell -> triangle indices whose xy-bbox overlaps it
    let mut buckets: Vec<Vec<u32>> = vec![Vec::new(); grid * grid];
    for (ti, t) in tris.iter().enumerate() {
        let mut x0 = f64::MAX;
        let mut x1 = f64::MIN;
        let mut y0 = f64::MAX;
        let mut y1 = f64::MIN;
        for p in t {
            x0 = x0.min(p.x);
            x1 = x1.max(p.x);
            y0 = y0.min(p.y);
            y1 = y1.max(p.y);
        }
        let gx = |v: f64, lo: f64, span: f64| {
            (((v - lo) / span) * grid as f64).floor().max(0.0) as usize
        };
        let (cx0, cx1) = (gx(x0, lo.0, w).min(grid - 1), gx(x1, lo.0, w).min(grid - 1));
        let (cy0, cy1) = (gx(y0, lo.1, h).min(grid - 1), gx(y1, lo.1, h).min(grid - 1));
        for cy in cy0..=cy1 {
            for cx in cx0..=cx1 {
                buckets[cy * grid + cx].push(ti as u32);
            }
        }
    }

    // deterministic jitter so rays do not land exactly on shared edges
    let mut h64: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut jit = || {
        h64 ^= h64 << 13;
        h64 ^= h64 >> 7;
        h64 ^= h64 << 17;
        ((h64 >> 11) as f64) / ((1u64 << 53) as f64)
    };

    let mut total = 0.0;
    let mut crossings: Vec<f64> = Vec::with_capacity(16);
    for cy in 0..grid {
        for cx in 0..grid {
            let x = lo.0 + (cx as f64 + 0.37 + 0.26 * jit()) * w / grid as f64;
            let y = lo.1 + (cy as f64 + 0.41 + 0.18 * jit()) * h / grid as f64;
            crossings.clear();
            for &ti in &buckets[cy * grid + cx] {
                let t = &tris[ti as usize];
                // barycentric point-in-triangle in xy, then interpolate z
                let (ax, ay) = (t[0].x, t[0].y);
                let (bx, by) = (t[1].x, t[1].y);
                let (cx2, cy2) = (t[2].x, t[2].y);
                let d = (by - cy2) * (ax - cx2) + (cx2 - bx) * (ay - cy2);
                if d.abs() < 1e-15 {
                    continue; // degenerate in projection
                }
                let l0 = ((by - cy2) * (x - cx2) + (cx2 - bx) * (y - cy2)) / d;
                let l1 = ((cy2 - ay) * (x - cx2) + (ax - cx2) * (y - cy2)) / d;
                let l2 = 1.0 - l0 - l1;
                if l0 < 0.0 || l1 < 0.0 || l2 < 0.0 {
                    continue;
                }
                crossings.push(l0 * t[0].z + l1 * t[1].z + l2 * t[2].z);
            }
            if crossings.len() < 2 {
                continue;
            }
            crossings.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            // Two triangles sharing an edge both report a crossing at the same z.
            // That is ONE surface crossing, not two — collapse duplicates or the
            // inside/outside pairing flips and the answer goes wild. This is the
            // step that makes ray parity survive concave corners and shared edges.
            let eps = 1e-9 * (hi.2 - lo.2).max(1.0);
            let mut dedup: Vec<f64> = Vec::with_capacity(crossings.len());
            for &z in crossings.iter() {
                if dedup.last().map(|&p| (z - p).abs() > eps).unwrap_or(true) {
                    dedup.push(z);
                }
            }
            crossings = dedup;
            if crossings.len() < 2 {
                continue;
            }
            // spans: [0,1) outside, [1,2) inside, [2,3) outside, ...
            let mut k = 0;
            while k + 1 < crossings.len() {
                total += crossings[k + 1] - crossings[k];
                k += 2;
            }
        }
    }
    total * cell_area
}

/// **Winding-free projected area.** The measurement primitive you can trust.
///
/// Sum the area of every tessellation triangle that lies wholly in the plane
/// `axis = coord`, using the triangle's *magnitude* of cross product — no
/// orientation, no divergence theorem, no welded connectivity. This answers
/// questions like "did the hole really break the top face?" with an exact
/// expected value (`π r²` per hole).
///
/// Why you need this: measured on monstertruck 0.4.3, boolean output is `Closed`
/// but NOT `Oriented`, and every orientation-dependent measurement (signed
/// volume, signed area, ray parity on thin features) gives a different wrong
/// answer. Projected area gives the same *right* answer every time:
///
/// ```text
/// L-bracket floor top face (x ∈ [6,80], y ∈ [0,40]) = 74 × 40 = 2960.00 mm²
/// after one Ø4 through-hole                          = 2947.43 mm²
/// removed                                            =   12.57 mm² = π r²  ✓
/// ```
///
/// `axis` is 0/1/2 for x/y/z.
pub fn projected_area(solid: &Solid, axis: usize, coord: f64, tess_tol: f64) -> f64 {
    use monstertruck::meshing::prelude::*;
    let mesh = solid.triangulation(tess_tol).to_polygon();
    let pos = mesh.positions();
    let at = |p: Point3| -> f64 {
        match axis {
            0 => p.x,
            1 => p.y,
            _ => p.z,
        }
    };
    let mut area = 0.0;
    for f in mesh.face_iter() {
        for k in 1..f.len().saturating_sub(1) {
            let (a, b, c) = (pos[f[0].pos], pos[f[k].pos], pos[f[k + 1].pos]);
            if (at(a) - coord).abs() > 1e-4
                || (at(b) - coord).abs() > 1e-4
                || (at(c) - coord).abs() > 1e-4
            {
                continue;
            }
            let n = (b - a).cross(c - a);
            area += 0.5 * n.magnitude();
        }
    }
    area
}
