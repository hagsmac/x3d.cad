//! Probe: the classic killer — coincident / coplanar faces in a boolean.
use monstertruck::modeling::*;
use monstertruck::modeling::primitive;

fn boxy(x0: f64, y0: f64, z0: f64, x1: f64, y1: f64, z1: f64) -> Solid {
    primitive::cuboid(BoundingBox::from_iter([
        Point3::new(x0, y0, z0),
        Point3::new(x1, y1, z1),
    ]))
}

fn report(label: &str, r: std::result::Result<Solid, monstertruck::solid::ShapeOpsError>) {
    match r {
        Ok(s) => println!("  OK   {label:<46} -> {} faces", s.boundaries()[0].len()),
        Err(e) => println!("  FAIL {label:<46} -> {e}"),
    }
}

/// Tolerance ladder: the boolean is only as good as the tol you hand it, and
/// the *window* is feature-relative. This is the single most useful tool here.
fn ladder(label: &str, mut op: impl FnMut(f64) -> std::result::Result<Solid, monstertruck::solid::ShapeOpsError>) {
    print!("  {label:<44}");
    for tol in [1e-4, 5e-4, 1e-3, 5e-3, 1e-2, 5e-2, 1e-1, 5e-1] {
        match op(tol) {
            Ok(s) => print!(" [{tol:e}:OK {}f]", s.boundaries()[0].len()),
            Err(_) => print!(" [{tol:e}:--]"),
        }
    }
    println!();
}

fn main() {
    let plate = boxy(0.0, 0.0, 0.0, 80.0, 50.0, 6.0);

    // 1. exact face-on-face contact: wall sits exactly on z=0..6 slab top
    let wall_exact = boxy(0.0, 0.0, 0.0, 80.0, 6.0, 45.0);
    report("or(plate, wall flush at y=0, z=0)", monstertruck::solid::or(&plate, &wall_exact, 0.05));

    // 2. wall pushed down so it overlaps in z (no coplanar bottom)
    let wall_down = boxy(0.0, 0.0, -0.2, 80.0, 6.0, 45.0);
    report("or(plate, wall z=-0.2)", monstertruck::solid::or(&plate, &wall_down, 0.05));

    // 3. wall inset in y so only one face is coplanar (y=0)
    let wall_in = boxy(0.0, 0.0, -0.2, 80.0, 5.999, 45.0);
    report("or(plate, wall z=-0.2, y=5.999)", monstertruck::solid::or(&plate, &wall_in, 0.05));

    let cut2 = boxy(20.0, 0.0, 5.9, 30.0, 10.0, 20.0);
    ladder("or(plate, wall z=-0.2)", |t| monstertruck::solid::or(&plate, &wall_down, t));

    // 4. coplanar side walls: two cubes sharing the x=40 plane exactly
    let a = boxy(0.0, 0.0, 0.0, 40.0, 10.0, 10.0);
    let b = boxy(40.0, 0.0, 0.0, 80.0, 10.0, 10.0);
    report("or(cube, cube sharing exact x=40 plane)", monstertruck::solid::or(&a, &b, 0.05));

    // 5. same, with 0.1 overlap
    let b2 = boxy(39.9, 0.0, 0.0, 80.0, 10.0, 10.0);
    report("or(cube, cube overlapping 0.1)", monstertruck::solid::or(&a, &b2, 0.05));
    ladder("or(cube40, cube@39.9)", |t| monstertruck::solid::or(&a, &b2, t));
    let b3 = boxy(30.0, 0.0, 0.0, 80.0, 10.0, 10.0);
    ladder("or(cube40, cube@30 overlap10)", |t| monstertruck::solid::or(&a, &b3, t));
    ladder("and(plate, !cut@z=5.9)", |t| { let mut c = cut2.clone(); c.not(); monstertruck::solid::and(&plate, &c, t) });
    ladder("and(cube40, !hole)", |t| {
        let w = primitive::circle(Point3::new(10.25,5.0,-1.0), Point3::new(10.0,5.0,-1.0), Vector3::unit_z(), 16);
        let f: Face = builder::try_attach_plane(&[w]).unwrap();
        let mut h: Solid = builder::extrude(&f, Vector3::unit_z()*12.0);
        h.not();
        monstertruck::solid::and(&a, &h, t)
    });

    // 6. subtract where tool face is coplanar with target face
    let cut = boxy(20.0, 0.0, 6.0, 30.0, 10.0, 20.0);
    report("and(plate, !cut) tool sitting exactly on z=6", {
        let mut c = cut.clone();
        c.not();
        monstertruck::solid::and(&plate, &c, 0.05)
    });
    let cut2 = boxy(20.0, 0.0, 5.9, 30.0, 10.0, 20.0);
    report("and(plate, !cut) tool dipping to z=5.9", {
        let mut c = cut2.clone();
        c.not();
        monstertruck::solid::and(&plate, &c, 0.05)
    });
}
