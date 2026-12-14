//! Parametric parts and — more importantly — *tool solids*.
//!
//! Two ideas that will save you weeks:
//!
//! * **Monolithic profiles beat unions.** If two "features" share a face or a
//!   plane, model them as one planar profile and extrude once. The boolean
//!   never runs, so it can never fail.
//! * **Tools are solids too.** A hole is not an operation, it is a cylinder you
//!   subtract. Model your tooling explicitly ([`pin`], [`slot`], [`chamfer_tool`])
//!   and *overshoot* the part by ε on both ends so no boolean input face is
//!   coplanar with a target face.

use crate::geom::{self, Frame};
use crate::kernel::*;
use crate::math::*;
use crate::{OVERSHOOT, boxed};

/// An L-shaped bracket built as **one** planar profile in the XZ plane, then
/// extruded along +Y by `width`.
///
/// Local frame, in mm:
/// ```text
///   z
///   ^   +--------+
///   |   |        |
///   |   | upright|  wall tall
///   |   +----+---+   <- 6 mm corner
///   |        |floor|  thick deep
///   +--------+----+--> x
///             arm
/// ```
/// * floor: `x in [0, arm]`, `z in [0, thick]`
/// * upright: `x in [0, thick]`, `z in [0, wall]`
/// * extrusion: `y in [0, width]`
///
/// Everything downstream (holes, boss, chamfer) can then use the obvious axes:
/// floor holes along **Z**, upright holes along **X**, slot along **Z**.
pub fn l_bracket(arm: f64, wall: f64, thick: f64, width: f64) -> crate::MResult<Solid> {
    let profile = [
        (0.0, 0.0),
        (arm, 0.0),
        (arm, thick),
        (thick, thick),
        (thick, wall),
        (0.0, wall),
    ];
    geom::extrude_polygon(&geom::xz(), &profile, width)
}

/// A U / channel-section (floor + two walls) as **one** profile, one extrude.
/// `length` is along X, `height` along Y, extrusion depth along Z.
pub fn channel(length: f64, height: f64, wall: f64, depth: f64) -> crate::MResult<Solid> {
    let profile = [
        (0.0, 0.0),
        (length, 0.0),
        (length, height),
        (length - wall, height),
        (length - wall, wall),
        (wall, wall),
        (wall, height),
        (0.0, height),
    ];
    geom::extrude_polygon(&geom::xy(), &profile, depth)
}

/// A rectangular plate.
pub fn plate(x0: f64, y0: f64, z0: f64, x1: f64, y1: f64, z1: f64) -> Solid {
    boxed((x0.min(x1), y0.min(y1), z0.min(z1)), (x0.max(x1), y0.max(y1), z0.max(z1)))
}

/// A cylinder whose axis is +Z, `z0..z1` tall, centred at `(cx, cy)`.
/// `division` = number of exact arc edges in the B-rep (8–16 is the sweet spot
/// for booleans; raise it only for the final tessellation-quality render).
pub fn pin_z(cx: f64, cy: f64, r: f64, z0: f64, z1: f64, division: usize) -> Solid {
    let base = Point3::new(cx, cy, z0);
    let wire = geom::circle_wire(base, Vector3::unit_z(), r, division);
    let cap: Face = builder::try_attach_plane(&[wire]).expect("circle is planar");
    builder::extrude(&cap, Vector3::unit_z() * (z1 - z0))
}

/// A through-hole *tool*: a cylinder that pokes `OVERSHOOT` out of both faces
/// and is already inverted (`.not()`), so it goes straight into `solid::and`.
pub fn through_hole(cx: f64, cy: f64, r: f64, z0: f64, z1: f64, division: usize) -> Solid {
    through_hole_over(cx, cy, r, z0, z1, division, OVERSHOOT)
}

/// As [`through_hole`] but with an explicit overshoot.
///
/// **Measured minimum overshoot is geometry dependent** — 0.05 mm was enough for
/// a Ø4 hole in a 6 mm plate, but the same plate with a Ø3.2 cross-hole and a
/// 12 mm slot needed 0.5 mm before the boolean would close. When a cut fails at
/// `OVERSHOOT`, multiply it by 10 before you touch anything else.
pub fn through_hole_over(cx: f64, cy: f64, r: f64, z0: f64, z1: f64, division: usize, over: f64) -> Solid {
    let mut s = pin_z(cx, cy, r, z0 - over, z1 + over, division);
    s.not();
    s
}

/// A hole along an arbitrary axis, expressed as a capped cylinder tool.
/// `origin` should sit `-OVERSHOOT` before the entry face; `depth` runs along
/// `axis`. Returns an inverted solid ready for subtraction.
pub fn hole_along(origin: Point3, axis: Vector3, r: f64, depth: f64, division: usize) -> Solid {
    hole_along_over(origin, axis, r, depth, division, OVERSHOOT)
}

/// As [`hole_along`] with an explicit overshoot. `origin` is the *entry* face.
pub fn hole_along_over(origin: Point3, axis: Vector3, r: f64, depth: f64, division: usize, over: f64) -> Solid {
    let axis = axis.normalize();
    let f = Frame::new(origin, axis);
    let wire = geom::circle_wire(origin, axis, r, division);
    let cap: Face = builder::try_attach_plane(&[wire]).expect("circle is planar");
    let mut s: Solid = builder::extrude(&cap, axis * (depth + 2.0 * over));
    let _ = f;
    // shift back so the overshoot is on both ends
    s = geom::at(&s, -axis * over);
    s.not();
    s
}

/// A slot (stadium) through-hole: two radii + a rectangle, one planar profile.
/// Extruded along `axis` with overshoot; inverted and ready to subtract.
pub fn slot(center: Point3, axis: Vector3, dir2d: (f64, f64), length: f64, r: f64, depth: f64) -> Solid {
    slot_over(center, axis, dir2d, length, r, depth, OVERSHOOT)
}

/// As [`slot`] with an explicit overshoot. Slots are the least robust feature in
/// this lab: their side walls are plane-plane intersections *and* they carry two
/// near-tangential arc joins, so budget a generous overshoot.
pub fn slot_over(center: Point3, axis: Vector3, dir2d: (f64, f64), length: f64, r: f64, depth: f64, over: f64) -> Solid {
    let axis = axis.normalize();
    let frame = Frame::new(center, axis);
    let d = (dir2d.0, dir2d.1);
    let l = (d.0 * d.0 + d.1 * d.1).sqrt().max(1e-9);
    let d = (d.0 / l, d.1 / l);
    // capsule: semicircle + straight + semicircle + straight, coarse polygonal
    let n = 8;
    let mut pts = Vec::new();
    let a0 = (-d.1).atan2(d.0);
    for k in 0..=n {
        let t = a0 - std::f64::consts::PI * (k as f64) / (n as f64);
        pts.push((d.0 * length / 2.0 + r * t.cos(), d.1 * length / 2.0 + r * t.sin()));
    }
    for k in 0..=n {
        let t = a0 + std::f64::consts::PI - std::f64::consts::PI * (k as f64) / (n as f64);
        pts.push((-d.0 * length / 2.0 + r * t.cos(), -d.1 * length / 2.0 + r * t.sin()));
    }
    let mut s = geom::extrude_polygon(&frame, &pts, depth + 2.0 * over)
        .expect("stadium profile is simple");
    s = geom::at(&s, -axis * over);
    s.not();
    s
}

/// A 45° chamfer tool: a triangular prism, extruded along the frame normal.
///
/// The frame's **origin is the nose you keep** — the tool occupies the square
/// `[0, size]²` in frame coordinates minus the triangle that touches the origin,
/// i.e. it cuts the corner diagonally opposite the origin.
///
/// ```
/// # use monstertruck_lab::{geom, parts, kernel::*};
/// // knock the outer top corner off an upright standing at x=0, top face z=40
/// let f = geom::Frame::new(Point3::new(0.0, 0.0, 39.0), Vector3::unit_y());
/// let tool = parts::chamfer_tool(&f, 1.0, 40.0);
/// ```
///
/// Why a tool and not a fillet: monstertruck's rolling-ball fillet handles
/// *isolated* edges and simple chains, but not the three-way corner where two
/// filleted edges meet (observed panic, 0.4.3). A chamfer tool is boring,
/// robust, and manufacturable — it is what you actually want at a corner.
pub fn chamfer_tool(frame: &Frame, size: f64, length: f64) -> Solid {
    chamfer_tool_over(frame, size, length, OVERSHOOT)
}

/// As [`chamfer_tool`] with an explicit overshoot.
pub fn chamfer_tool_over(frame: &Frame, size: f64, length: f64, over: f64) -> Solid {
    // (0,0) stays; cut the opposite corner
    let profile = [(size, 0.0), (size, size), (0.0, size)];
    let mut s = geom::extrude_polygon(frame, &profile, length + 2.0 * over)
        .expect("triangle profile is simple");
    s = geom::at(&s, -frame.w * over);
    s.not();
    s
}

/// A 45° chamfer tool for a straight edge, expressed in terms of the **nose**
/// (the sharp corner to remove) and two vectors pointing **into the material**.
///
/// * `nose` — the midpoint of the edge you want to knock off (not an end!).
/// * `u_in`, `v_in` — unit-ish directions from `nose` into the material; their
///   cross product gives the edge direction, and the tool is built symmetric
///   along it, so you do not have to care about its sign.
/// * `leg` — how far the chamfer reaches along each inward direction.
/// * `over` — how far the tool pokes out past the nose, past the far legs, and
///   past both edge ends.
///
/// The tool occupies the corner triangle between the two faces, so it is a plain
/// subtractive solid: `solid::and(&part, &tool, tol)`.
///
/// **Why this exists.** Three things go wrong when you hand-roll a chamfer cut:
///   1. a tool face coplanar with a part face makes the boolean fail (measured:
///      always), so every face of the tool must be offset by `over`;
///   2. the extrusion direction from `u × v` may point out of the part, so the
///      tool must be centred on the edge, not started at the nose;
///   3. after subtraction the chamfer plane looks like a fillet, but the *corner
///      where two chamfers meet* is a plain triangle — which is exactly what
///      `fillet_edges` cannot produce (measured: panics on 12-edge chains).
///
/// Returns the tool already inverted, ready for `solid::and`.
pub fn edge_chamfer(nose: Point3, u_in: Vector3, v_in: Vector3, leg: f64, length: f64, over: f64) -> Solid {
    let u = u_in.normalize();
    let v = v_in.normalize();
    let w = u.cross(v).normalize();

    // local (a, b) coords: a along u (inward), b along v (inward)
    let lo = -over;
    let hi = leg + over;
    // the removed corner: everything with a + b <= leg, clipped to a box
    let profile = [
        (lo, hi),
        (hi, lo),
        (lo, lo),
    ];
    let frame = Frame { origin: nose, u, v, w };
    let mut s = geom::extrude_polygon(&frame, &profile, length + 2.0 * over)
        .expect("chamfer triangle profile");
    // centre the extrusion on the edge so `w`'s sign does not matter
    s = geom::at(&s, -w * (length / 2.0 + over));
    s.not();
    s
}

/// A boss: a plate with a raised cylindrical pad, unioned with a deliberate
/// *sink* so no two faces are coplanar. This is the pattern that makes `or()`
/// survive: always overlap, never touch.
pub fn boss(plate: Solid, cx: f64, cy: f64, r: f64, z_top: f64, sink: f64, division: usize) -> crate::MResult<Solid> {
    let (_, hi) = geom::solid_bbox(&plate);
    let pad = pin_z(cx, cy, r, hi.2 - sink, z_top, division);
    monstertruck::solid::or(&plate, &pad, 0.01)
        .map_err(|_| monstertruck::modeling::errors::Error::FromTopology(
            monstertruck::topology::errors::Error::NotClosedShell))
}

/// A triangular gusset (right-angle rib) as one profile extrusion.
/// Corner at `(x, y)`, legs `lx` and `ly`, extruded `depth` along +Z.
pub fn gusset(x: f64, y: f64, lx: f64, ly: f64, depth: f64) -> crate::MResult<Solid> {
    geom::extrude_polygon(&geom::xy(), &[(x, y), (x + lx, y), (x, y + ly)], depth)
}
