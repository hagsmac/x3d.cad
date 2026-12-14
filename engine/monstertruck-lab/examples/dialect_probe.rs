//! Probe: what *shape dialect* the boolean engine tolerates.
//! Hypothesis under test: coincident/coplanar face pairs are the killer,
//! and monolithic profile extrusion avoids the union entirely.
use monstertruck::modeling::*;
use monstertruck::modeling::{builder, primitive};

fn boxy(a: (f64, f64, f64), b: (f64, f64, f64)) -> Solid {
    primitive::cuboid(BoundingBox::from_iter([
        Point3::new(a.0, a.1, a.2),
        Point3::new(b.0, b.1, b.2),
    ]))
}

fn report(label: &str, r: std::result::Result<Solid, monstertruck::solid::ShapeOpsError>) {
    match r {
        Ok(s) => println!("  OK   {label:<52} -> {} faces", s.boundaries()[0].len()),
        Err(e) => println!("  FAIL {label:<52} -> {e}"),
    }
}

fn main() {
    let a = boxy((0.0, 0.0, 0.0), (40.0, 10.0, 10.0));

    // 1. overlap, coplanar in y and z (bad)
    let b_flat = boxy((30.0, 0.0, 0.0), (80.0, 10.0, 10.0));
    report("or: coplanar y,z faces", monstertruck::solid::or(&a, &b_flat, 0.05));

    // 2. overlap, epsilon-inflated in y and z only (x overlap stays real)
    let b_infl = boxy((30.0, -0.3, -0.3), (80.0, 10.3, 10.3));
    report("or: inflated in y,z (no coplanar faces)", monstertruck::solid::or(&a, &b_infl, 0.05));

    // 3. fully generic overlap
    let b_gen = boxy((30.3, 1.7, 2.1), (80.0, 8.9, 9.3));
    report("or: fully generic overlap", monstertruck::solid::or(&a, &b_gen, 0.05));

    // 4. subtract a through-hole with tangential walls? use epsilon overshoot
    let hole = {
        let w = primitive::circle(
            Point3::new(10.0 + 2.0, 5.0, -1.0),
            Point3::new(10.0, 5.0, -1.0),
            Vector3::unit_z(),
            16,
        );
        let f: Face = builder::try_attach_plane(&[w]).unwrap();
        let mut s: Solid = builder::extrude(&f, Vector3::unit_z() * 12.0);
        s.not();
        s
    };
    report("and: through hole r=2, eps overshoot", monstertruck::solid::and(&a, &hole, 0.01));
    report("and: through hole r=2, tol .001", monstertruck::solid::and(&a, &hole, 0.001));

    // 5. MONOLITHIC L-profile: no union at all
    let p = [
        (0.0, 0.0, 0.0),
        (80.0, 0.0, 0.0),
        (80.0, 50.0, 0.0),
        (0.0, 50.0, 0.0),
    ];
    // L-shape in the XZ-ish sense: profile in XY, extrude in Z
    let prof = [
        (0.0, 0.0),
        (80.0, 0.0),
        (80.0, 6.0),
        (6.0, 6.0),
        (6.0, 50.0),
        (0.0, 50.0),
    ];
    let verts: Vec<_> = prof
        .iter()
        .map(|(x, y)| builder::vertex(Point3::new(*x, *y, 0.0)))
        .collect();
    let wire: Wire = (0..verts.len())
        .map(|i| builder::line(&verts[i], &verts[(i + 1) % verts.len()]))
        .collect();
    let _ = p;
    match monstertruck::modeling::profile::solid_from_planar_profile::<Curve, Surface>(
        vec![wire.clone()],
        Vector3::unit_z() * 40.0,
    ) {
        Ok(s) => println!("  OK   monolithic L profile -> {} faces, cond {:?}", s.boundaries()[0].len(), s.boundaries()[0].shell_condition()),
        Err(e) => println!("  FAIL monolithic L profile -> {e:?}"),
    }
    match monstertruck::modeling::profile::solid_from_planar_profile::<Curve, Surface>(
        vec![wire],
        Vector3::unit_z() * 40.0,
    ) {
        Ok(s) => {
            let mut s = s;
            // punch 2 holes in the flat leg
            for (i, (x, y)) in [(20.0, 3.0), (60.0, 3.0)].iter().enumerate() {
                let w = primitive::circle(
                    Point3::new(x + 2.0, *y, -1.0),
                    Point3::new(*x, *y, -1.0),
                    Vector3::unit_z(),
                    16,
                );
                let f: Face = builder::try_attach_plane(&[w]).unwrap();
                let mut h: Solid = builder::extrude(&f, Vector3::unit_z() * 8.0);
                h.not();
                match monstertruck::solid::and(&s, &h, 0.01) {
                    Ok(n) => { s = n; println!("  OK   L + hole {i} -> {} faces", s.boundaries()[0].len()); }
                    Err(e) => println!("  FAIL L + hole {i} -> {e}"),
                }
            }
        }
        Err(e) => println!("  {e:?}"),
    }
}
