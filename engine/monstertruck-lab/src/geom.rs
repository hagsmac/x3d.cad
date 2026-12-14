//! Geometry helpers: frames, planar profiles, edge identity, transforms.
//!
//! These are the "vocabulary" functions. They exist because the kernel's
//! builder works bottom-up (vertex → edge → wire → face → solid) and you will
//! write the same six lines forever unless you name them once.

use crate::kernel::*;
use crate::math::*;
use std::f64::consts::{FRAC_PI_2, PI};

/// A right-handed frame: where is the plane, which way is up.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub origin: Point3,
    pub u: Vector3,
    pub v: Vector3,
    pub w: Vector3,
}

impl Frame {
    /// Plane frame whose normal is `w`.
    pub fn new(origin: Point3, w: Vector3) -> Self {
        let w = w.normalize();
        // pick an arbitrary vector that is not parallel to w
        let seed = if w.x.abs() < 0.9 {
            Vector3::unit_x()
        } else {
            Vector3::unit_y()
        };
        let u = seed.cross(w).normalize();
        let v = w.cross(u);
        Self { origin, u, v, w }
    }

    /// Lift a 2D point in this frame to 3D.
    pub fn lift(&self, x: f64, y: f64) -> Point3 {
        self.origin + self.u * x + self.v * y
    }

    /// Rotate a frame about its own normal (in-plane spin).
    pub fn spin(self, angle: f64) -> Self {
        let (s, c) = (angle.sin(), angle.cos());
        let u = self.u * c + self.v * s;
        let v = self.u * -s + self.v * c;
        Self { u, v, ..self }
    }
}

/// "Draw on the XZ plane, extrude along +Y" frame — use this for parts whose
/// natural section is a side view (L-brackets, channels, gussets).
pub fn xz() -> Frame {
    Frame {
        origin: Point3::origin(),
        u: Vector3::unit_x(),
        v: Vector3::unit_z(),
        w: Vector3::unit_y(),
    }
}

/// The default "draw on the XY plane, extrude along +Z" frame.
pub fn xy() -> Frame {
    Frame {
        origin: Point3::origin(),
        u: Vector3::unit_x(),
        v: Vector3::unit_y(),
        w: Vector3::unit_z(),
    }
}

/// A closed planar wire through a polygon given in *this frame's* 2D coords.
/// Winding does not matter: `attach_plane_normalized` fixes it, and
/// `solid_from_planar_profile` calls that for you.
pub fn polygon_wire(frame: &Frame, pts: &[(f64, f64)]) -> Wire {
    let verts: Vec<_> = pts.iter().map(|(x, y)| builder::vertex(frame.lift(*x, *y))).collect();
    (0..verts.len())
        .map(|i| builder::line(&verts[i], &verts[(i + 1) % verts.len()]))
        .collect()
}

/// A circular wire: `division` is the number of *exact arc edges*, not the
/// tessellation density. This distinction matters — it sets how much geometry
/// the boolean has to intersect, and (empirically) coarse circles 8–16 edges are
/// far more likely to survive a boolean than 64.
pub fn circle_wire(center: Point3, normal: Vector3, radius: f64, division: usize) -> Wire {
    let seed = Point3::new(
        center.x + radius * Frame::new(center, normal).u.x,
        center.y + radius * Frame::new(center, normal).u.y,
        center.z + radius * Frame::new(center, normal).u.z,
    );
    primitive::circle(seed, center, normal, division)
}

/// Extrude a closed planar polygon into a solid, *normalising* loop winding
/// (outer CCW, holes CW) on the way in. Pass several wires to get holes.
///
/// This is the workhorse: one planar profile + one extrude = one clean solid
/// with no boolean involved. Prefer it over `or()` of two solids whenever the
/// cross-section is constant.
pub fn extrude_profile(frame: &Frame, loops: &[Vec<(f64, f64)>], height: f64) -> crate::MResult<Solid> {
    let wires: Vec<Wire> = loops.iter().map(|p| polygon_wire(frame, p)).collect();
    profile::solid_from_planar_profile::<Curve, Surface>(wires, frame.w * height)
}

/// Extrude a single polygon; see [`extrude_profile`].
pub fn extrude_polygon(frame: &Frame, pts: &[(f64, f64)], height: f64) -> crate::MResult<Solid> {
    extrude_profile(frame, &[pts.to_vec()], height)
}

/// A regular n-gon centred on a frame, circumradius `r`, phase `rot`.
pub fn ngon(n: usize, r: f64, rot: f64) -> Vec<(f64, f64)> {
    (0..n)
        .map(|i| {
            let t = rot + 2.0 * PI * i as f64 / n as f64;
            (r * t.cos(), r * t.sin())
        })
        .collect()
}

/// A rounded-rectangle outline approximated by `n` points per corner. Use this
/// when you want a corner radius *without* the fillet engine.
pub fn rounded_rect(w: f64, h: f64, r: f64, n_per_corner: usize) -> Vec<(f64, f64)> {
    let r = r.min(w / 2.0).min(h / 2.0);
    let mut pts = Vec::new();
    // corner centres in CCW order, each sweeping 90°
    let corners = [
        (w / 2.0 - r, -(h / 2.0 - r), -FRAC_PI_2),
        (w / 2.0 - r, h / 2.0 - r, 0.0),
        (-(w / 2.0 - r), h / 2.0 - r, FRAC_PI_2),
        (-(w / 2.0 - r), -(h / 2.0 - r), PI),
    ];
    for (cx, cy, start) in corners {
        for k in 0..=n_per_corner {
            let t = start + FRAC_PI_2 * (k as f64) / (n_per_corner as f64);
            pts.push((cx + r * t.cos(), cy + r * t.sin()));
        }
    }
    pts
}

/// A stroked polyline as a closed outline of constant width (`w/2` each side).
/// Cheap way to get ribs, gaskets and walls as planar profiles.
pub fn ribbon(path: &[(f64, f64)], width: f64) -> Vec<(f64, f64)> {
    let h = width / 2.0;
    let n = path.len();
    let mut left = Vec::with_capacity(n);
    let mut right = Vec::with_capacity(n);
    for i in 0..n {
        let p = path[i];
        let prev = path[if i == 0 { 0 } else { i - 1 }];
        let next = path[if i + 1 >= n { n - 1 } else { i + 1 }];
        let d = normalize2((next.0 - prev.0, next.1 - prev.1));
        let nrm = (-d.1, d.0);
        left.push((p.0 + nrm.0 * h, p.1 + nrm.1 * h));
        right.push((p.0 - nrm.0 * h, p.1 - nrm.1 * h));
    }
    right.reverse();
    left.extend(right);
    left
}

fn normalize2(d: (f64, f64)) -> (f64, f64) {
    let l = (d.0 * d.0 + d.1 * d.1).sqrt();
    if l < 1e-12 { (1.0, 0.0) } else { (d.0 / l, d.1 / l) }
}

/// Stable geometric key for a manifold edge, independent of which face owns it.
///
/// **Why this exists:** the B-rep stores one `Edge` per *face-use*. A cube gives
/// 24 edges, not 12. Filleting both copies of the same geometric edge makes the
/// kernel index out of bounds (observed on monstertruck 0.4.3). Dedupe first.
pub fn edge_key(e: &Edge) -> String {
    let (p, q) = (e.absolute_front().point(), e.absolute_back().point());
    let f = |x: f64| format!("{:.6}", x);
    let a = format!("{},{},{}", f(p.x), f(p.y), f(p.z));
    let b = format!("{},{},{}", f(q.x), f(q.y), f(q.z));
    if a <= b { format!("{a}|{b}") } else { format!("{b}|{a}") }
}

/// Deduplicate a shell's edges by geometry (see [`edge_key`]).
pub fn dedupe_edges(edges: &[Edge]) -> Vec<Edge> {
    let mut seen = std::collections::HashSet::new();
    edges
        .iter()
        .filter(|e| seen.insert(edge_key(e)))
        .cloned()
        .collect()
}

/// Select manifold edges of a shell whose direction is (anti)parallel to `dir`.
/// This is the poor-man's topological naming that actually works: "fillet the
/// four vertical edges" is a *direction + count* query, not an ID list.
pub fn edges_parallel_to(shell: &Shell, dir: Vector3, cos_tol: f64) -> Vec<Edge> {
    let d = dir.normalize();
    let all: Vec<Edge> = shell.edge_iter().collect();
    dedupe_edges(&all)
        .into_iter()
        .filter(|e| {
            let (p, q) = (e.absolute_front().point(), e.absolute_back().point());
            let chord = q - p;
            if chord.magnitude() < 1e-9 {
                return false;
            }
            chord.normalize().dot(d).abs() >= cos_tol
        })
        .collect()
}

/// Select deduped edges lying on the plane through `origin` with normal `n`.
pub fn edges_on_plane(shell: &Shell, origin: Point3, n: Vector3) -> Vec<Edge> {
    let nn = n.normalize();
    let all: Vec<Edge> = shell.edge_iter().collect();
    dedupe_edges(&all)
        .into_iter()
        .filter(|e| {
            let (p, q) = (e.absolute_front().point(), e.absolute_back().point());
            (p - origin).dot(nn).abs() < 1e-6 && (q - origin).dot(nn).abs() < 1e-6
        })
        .collect()
}

/// Axis-aligned bounding box of a solid, computed from its vertices.
pub fn solid_bbox(solid: &Solid) -> ((f64, f64, f64), (f64, f64, f64)) {
    let mut lo = (f64::INFINITY, f64::INFINITY, f64::INFINITY);
    let mut hi = (f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for v in solid.vertex_iter() {
        let p = v.point();
        lo = (lo.0.min(p.x), lo.1.min(p.y), lo.2.min(p.z));
        hi = (hi.0.max(p.x), hi.1.max(p.y), hi.2.max(p.z));
    }
    (lo, hi)
}

/// Translate a solid (Mapped<Matrix4> under the hood; cheap and exact).
pub fn at(solid: &Solid, dv: Vector3) -> Solid {
    builder::translated(solid, dv)
}

/// Rotate a solid about an axis.
pub fn rotated(solid: &Solid, origin: Point3, axis: Vector3, deg: f64) -> Solid {
    builder::rotated(solid, origin, axis, Rad(deg.to_radians()))
}
