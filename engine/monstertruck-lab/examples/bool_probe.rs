//! Probe: which boolean/dialect combinations actually survive the kernel?
//! This is the "poke it till it breaks" file. Run with
//! `cargo run --release --example bool_probe`

use monstertruck::modeling::*;
use monstertruck::modeling::{builder, primitive};

fn cube() -> Solid {
    primitive::cuboid(BoundingBox::from_iter([
        Point3::new(0.0, 0.0, 0.0),
        Point3::new(1.0, 1.0, 1.0),
    ]))
}

fn swept_cube() -> Solid {
    let v = builder::vertex(Point3::origin());
    let e = builder::extrude(&v, Vector3::unit_x());
    let f = builder::extrude(&e, Vector3::unit_y());
    builder::extrude(&f, Vector3::unit_z())
}

fn cyl(cx: f64, cy: f64, z0: f64, h: f64, r: f64, div: usize) -> Solid {
    let w = primitive::circle(Point3::new(cx + r, cy, z0), Point3::new(cx, cy, z0), Vector3::unit_z(), div);
    let f: Face = builder::try_attach_plane(&[w]).unwrap();
    builder::extrude(&f, Vector3::unit_z() * h)
}

fn try_and(label: &str, a: &Solid, b: &Solid, tol: f64) {
    let mut b = b.clone();
    b.not();
    match monstertruck::solid::and(a, &b, tol) {
        Ok(s) => println!("  OK   {label:<44} tol={tol:<6} -> {} shells, {} faces", s.boundaries().len(), s.boundaries()[0].len()),
        Err(e) => println!("  FAIL {label:<44} tol={tol:<6} -> {e}"),
    }
}

fn main() {
    println!("A) primitive cuboid - cylinder(piercing), various tol");
    let c = cube();
    let p = cyl(0.5, 0.5, -0.5, 2.0, 0.28, 8);
    for tol in [1e-3, 0.01, 0.05, 0.1] {
        try_and("cuboid - cyl(8 seg)", &c, &p, tol);
    }

    println!("B) swept cuboid - cylinder");
    let sc = swept_cube();
    for tol in [1e-3, 0.05] {
        try_and("swept - cyl(8 seg)", &sc, &p, tol);
    }

    println!("C) higher cylinder division");
    for div in [16usize, 32] {
        let p2 = cyl(0.5, 0.5, -0.5, 2.0, 0.28, div);
        try_and(&format!("cuboid - cyl({div} seg)"), &c, &p2, 0.05);
    }

    println!("D) blind hole (cylinder not piercing)");
    let p3 = cyl(0.5, 0.5, 0.7, 0.5, 0.28, 16);
    try_and("cuboid - blind cyl", &c, &p3, 0.05);

    println!("E) union of two overlapping cubes");
    let c2 = builder::translated(&c, Vector3::new(0.5, 0.5, 0.5));
    match monstertruck::solid::or(&c, &c2, 0.05) {
        Ok(s) => println!("  OK   or(cube, cube+0.5) -> {} faces", s.boundaries()[0].len()),
        Err(e) => println!("  FAIL or -> {e}"),
    }
}
