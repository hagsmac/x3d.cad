//! Foundation: the smallest possible "hello B-rep" on monstertruck 0.4.x.
//!
//! Run with: `cargo run --release --example build_probe`

use monstertruck::modeling::*;
use monstertruck::modeling::{builder, primitive};
use std::f64::consts::PI;

fn main() {
    // ---------------------------------------------------------------
    // 1. A cuboid three different ways. Same topology, different DNA.
    // ---------------------------------------------------------------
    let cube_box: Solid = primitive::cuboid(BoundingBox::from_iter([
        Point3::new(0.0, 0.0, 0.0),
        Point3::new(1.0, 1.0, 1.0),
    ]));
    println!("cuboid via primitive: {} faces", cube_box.boundaries()[0].len());

    let v = builder::vertex(Point3::origin());
    let e = builder::extrude(&v, Vector3::unit_x()); // Vertex -> Edge
    let f = builder::extrude(&e, Vector3::unit_y()); // Edge   -> Face
    let cube_swept: Solid = builder::extrude(&f, Vector3::unit_z()); // Face -> Solid
    println!("cuboid via sweep:     {} faces", cube_swept.boundaries()[0].len());

    // ---------------------------------------------------------------
    // 2. A cylinder: circle wire, cap it with a plane, extrude.
    // ---------------------------------------------------------------
    let circle = primitive::circle(
        Point3::new(0.3, 0.0, -0.2),
        Point3::new(0.6, 0.5, 0.0),
        Vector3::unit_z(),
        32,
    );
    let cap: Face = builder::try_attach_plane(&[circle]).expect("planar cap");
    let mut cylinder: Solid = builder::extrude(&cap, Vector3::unit_z() * 1.4);
    println!("cylinder: {} faces", cylinder.boundaries()[0].len());

    // ---------------------------------------------------------------
    // 3. Boolean: `not()` flips orientation so AND becomes subtraction.
    // ---------------------------------------------------------------
    cylinder.not();
    match monstertruck::solid::and(&cube_box, &cylinder, 0.05) {
        Ok(punched) => {
            let shell = &punched.boundaries()[0];
            println!("punched: {} faces, condition {:?}", shell.len(), shell.shell_condition());
        }
        Err(e) => println!("boolean failed: {e:?}"),
    }

    // ---------------------------------------------------------------
    // 4. Where did all my information go? Tessellate at one tolerance.
    // ---------------------------------------------------------------
    use monstertruck::meshing::prelude::*;
    let mesh = cube_swept.triangulation(0.01).to_polygon();
    println!(
        "tessellation: {} tris, {} positions",
        mesh.face_iter().count(),
        mesh.positions().len()
    );

    // Sanity: sample a curve on the swept cube.
    let edge = cube_swept
        .boundaries()
        .iter()
        .flat_map(|s| s.edge_iter())
        .next()
        .unwrap();
    let c = edge.curve();
    let p0 = c.subs(0.0);
    let p1 = c.subs(1.0);
    println!("first edge {p0:?} -> {p1:?}, len {:.3}", (p1 - p0).magnitude());
    let _ = PI;
}
