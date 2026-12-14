//! # inspect — look before you cut
//!
//! Runs only the *base* ops of a tape, then prints the solid's bbox, per-face
//! plane/orientation census and projected area on every one of the six
//! axis-aligned planes. That table is what tells you which plane an area witness
//! must be taken on; guessing it is how a cut reports "removed 0.000 mm^2".

use monstertruck::meshing::prelude::*;
use monstertruck::modeling::Solid;
use monstertruck_lab::{diag, geom};
use std::fmt::Write as _;

use crate::ops::Executor;
use crate::x3d;

pub fn run(path: &str) -> Executor {
    let bytes = std::fs::read(path).expect("read scene");
    let scene = x3d::parse(&bytes).expect("parse scene");
    let mut ex = Executor::new(&scene.sha256);
    for op in &scene.ops {
        // base ops only: stop at the first thing that changes faces by subtraction
        if matches!(op.kind.as_str(), "through_hole" | "hole_along" | "slot" | "chamfer") {
            break;
        }
        ex.run(op);
    }
    ex
}

pub fn report(ex: &mut Executor) -> String {
    let Some(s) = ex.solid() else { return "no solid".into() };
    let mut o = String::new();
    let (lo, hi) = geom::solid_bbox(s);
    let _ = writeln!(o, "bbox lo=({:.3},{:.3},{:.3}) hi=({:.3},{:.3},{:.3})", lo.0, lo.1, lo.2, hi.0, hi.1, hi.2);
    let _ = writeln!(o, "size = {:.3} x {:.3} x {:.3}", hi.0-lo.0, hi.1-lo.1, hi.2-lo.2);
    let a = diag::audit_carriers(s);
    let _ = writeln!(o, "faces={} planes={} nurbs={} revolution={} unique_surfaces={}",
        a.total_faces, a.planes, a.nurbs, a.revolutions, a.unique_surfaces);
    let m = s.triangulation(0.05).to_polygon();
    let _ = writeln!(o, "mesh faces={} positions={}", m.face_iter().count(), m.positions().len());
    let _ = writeln!(o, "{:<24} {:>12}", "plane", "projected mm^2");
    for (axis, name) in [(0, "x=lo"), (0, "x=hi"), (1, "y=lo"), (1, "y=hi"), (2, "z=lo"), (2, "z=hi")] {
        let coord = if name.ends_with("lo") {
            match axis { 0 => lo.0, 1 => lo.1, _ => lo.2 }
        } else {
            match axis { 0 => hi.0, 1 => hi.1, _ => hi.2 }
        };
        let area = diag::projected_area(s, axis, coord, 0.02);
        let _ = writeln!(o, "{name:<24} {coord:>10.3} {area:>12.3}");
    }
    o
}

/// Silence the unused import when built without the mesh census.
#[allow(dead_code)]
fn _t(_: &Solid) {}
