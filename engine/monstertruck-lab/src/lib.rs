//! # monstertruck-lab
//!
//! A hacker's workbench for the [`monstertruck`] B-rep kernel (v0.4.x).
//!
//! Everything here is deliberately *instrumented*. The point is not to draw a
//! shape — it is to make the kernel's behaviour **observable and tunable**:
//! tolerances, tessellation quality, boolean robustness, fillet limits, mesh
//! mass properties, STEP/OBJ/STL output.
//!
//! ## The mental model you need before you touch anything
//!
//! A B-rep solid is **not** a mesh. It is:
//!
//! ```text
//! Solid ── Vec<Shell>      (outer boundary + optional void shells)
//!   Shell ── Vec<Face>     (each Face = one untrimmed surface + trimmed wires)
//!     Face ── Wire         ("outer loop", plus inner loops = holes)
//!       Wire ── [Edge]     (ordered, oriented; last back == first front)
//!         Edge ── Vertex, Vertex, Curve   (the *exact* analytic carrier)
//! ```
//!
//! The moment you tessellate (`triangulation(tol)`) you leave this world and
//! enter a triangle soup that no longer knows what a cylinder is. **Every
//! downstream bug is a question of which world you are in.**
//!
//! ## Four laws of this kernel (learned the hard way — see `examples/probe_*.rs`)
//!
//! 1. **One edge per face-use.** A manifold edge is stored *twice* (once in each
//!    adjacent face, with opposite orientation). Asking a `Shell` for its edges
//!    gives you 24 for a cube, not 12. Deduplicate by geometric key
//!    ([`geom::dedupe_edges`]) before feeding the fillet or any adjacency logic.
//! 2. **Booleans are tolerance-driven and they fail loudly, not gracefully.**
//!    `tol` is not "precision", it is the *world scale at which points are
//!    assumed welded*. Too small relative to your features and the result shell
//!    is not closed; too large and features dissolve. Use [`robust::ladder`].
//! 3. **Coincident faces are poison.** Two boxes that share an exact face plane
//!    usually lose the union. Inflate one operand by ε in the *non-essential*
//!    axes, or build a single planar profile and extrude it once
//!    ([`parts::l_bracket`]) instead of unioning solids.
//! 4. **Report, don't assert.** Booleans return `Result`; the fillet can *panic*;
//!    a tessellator can return an empty mesh. Wrap the edges of your pipeline in
//!    `catch_unwind` and validate with [`diag::SolidReport`] before you believe
//!    anything.
//!
//! ## Where to poke
//!
//! | file | what it teaches |
//! |---|---|
//! | [`geom`] | points, frames, edge dedupe, planar profiles, transforms |
//! | [`parts`] | monolithic-profile bracket, pins, plates, tool solids |
//! | [`robust`] | tolerance ladders, validity gates, panic containment |
//! | [`diag`] | genus/Euler characteristic, volume/area/CoM, tessellation cost |
//! | [`io`] | OBJ / STL / STEP writers with honest reporting |

use monstertruck::modeling::*;

pub mod diag;
pub mod geom;
pub mod io;
pub mod parts;
pub mod robust;

/// Bring the math traits (`InnerSpace::normalize`, `EuclideanSpace::origin`,
/// `MetricSpace::magnitude`, …) into scope. The kernel re-exports cgmath 0.18,
/// so call sites need this prelude to call `.normalize()` at all.
pub mod math {
    pub use monstertruck::core::cgmath::prelude::*;
    pub use monstertruck::core::{cgmath_extend_traits::*, Rad};
}

/// Re-export the kernel surface this lab builds on, so downstream code never
/// has to guess versions or import paths.
pub mod kernel {
    pub use monstertruck::modeling::{
        builder, primitive, profile, FilletOptions, FilletProfile, RadiusSpec, Solid, Shell, Face,
        Wire, Edge, Vertex, Curve, Surface, Point3, Vector3, Vector2, Rad,
    };
    pub use monstertruck::solid;
    pub use monstertruck::step;
    pub use monstertruck::mesh;
    pub use monstertruck::meshing;
}

/// The kernel's modeling result alias, renamed so it never collides with the
/// `Result<T, E>` every Rust file expects.
pub type MResult<T> = std::result::Result<T, monstertruck::modeling::errors::Error>;

/// The lab's canonical scalar type for coordinates.
pub type Scalar = f64;

/// Small ε used when a solid tool must *overshoot* a face to avoid coplanarity.
///
/// **This is the most important single number in the lab.** Measured behaviour
/// (`examples/stability_map.rs`) for a 6 mm plate with Ø4 holes:
///
/// * `0.0`  → the boolean *always* fails or returns an empty solid. A tool face
///   coplanar with a target face produces a degenerate intersection curve.
/// * `0.01` → works for `tol ≤ 1e-3`, thin margin.
/// * `0.05` → works for `tol ∈ [1e-4, 2e-3]`, the widest window. **Chosen.**
/// * `0.2`  → back to failing: a big overshoot re-introduces near-tangential
///   intersections at the tool's own seams.
///
/// Rule of thumb: `overshoot ≈ 1 % of the part's smallest bounding dimension`,
/// clamped to `[1e-3, 0.1]`. Re-measure for your part; the window is real but it
/// is not universal.
pub const OVERSHOOT: f64 = 0.05;

/// The paranoid overshoot. When a boolean fails at [`OVERSHOOT`], jump here
/// before changing anything else — measured on 0.4.3, a Ø3.2 cross-hole and a
/// 12 mm slot in a 6 mm plate both needed 0.5 mm while a Ø4 hole was happy with
/// 0.05 mm. Ten times the "obvious" value is a better default than the obvious
/// value.
pub const OVERSHOOT_SAFE: f64 = 0.5;

/// Build a `Solid` from an axis-aligned box given two corners.
pub fn boxed(a: (f64, f64, f64), b: (f64, f64, f64)) -> Solid {
    primitive::cuboid(BoundingBox::from_iter([
        Point3::new(a.0, a.1, a.2),
        Point3::new(b.0, b.1, b.2),
    ]))
}

/// Check whether a solid is *structurally* usable: non-empty, every shell
/// closed and connected. Deliberately **does not** test
/// `is_geometric_consistent()` — boolean output fails that test by design.
/// See [`robust::gate_topology`] for the reasoning.
pub fn is_valid(solid: &Solid) -> bool {
    robust::gate_topology(solid).is_ok()
}

/// Count faces across every shell (a solid may legitimately have void shells).
pub fn face_count(solid: &Solid) -> usize {
    solid.boundaries().iter().map(|s| s.len()).sum()
}
