//! The kernel's own doc example, measured. Does the hole exist?
use monstertruck_lab::{diag, io, kernel::*};
use monstertruck::modeling::*;
use std::f64::consts::PI;

fn main() {
    // exactly the crate's doctest: unit cube, r=0.3 cylinder, tol 0.05, div 4
    let cube: Solid = primitive::cuboid(BoundingBox::from_iter([
        Point3::new(-0.5, -0.5, 0.0),
        Point3::new(0.5, 0.5, 1.0),
    ]));
    let seed = builder::vertex(Point3::new(0.3, 0.0, -0.1));
    let rim = builder::revolve(&seed, Point3::new(0.0, 0.0, -0.1), Vector3::unit_z(), builder::SweepAngle::Closed, 4);
    let base = builder::try_attach_plane(&[rim]).unwrap();
    let mut cylinder: Solid = builder::extrude(&base, Vector3::unit_z() * 1.2);
    cylinder.not();
    let punched = monstertruck::solid::and(&cube, &cylinder, 0.05).unwrap();

    let c = diag::measure(&cube, 0.01);
    let p = diag::measure(&punched, 0.01);
    // 4-gon prism of "radius" 0.3: area = 2 sin(pi/4) r^2 = 1.4142*0.09
    let hole_vol = 0.5 * 4.0 * 0.09 * (PI / 2.0).sin() * 1.0;
    println!("cube   : vol {:.4} area {:.4}   (exact 1.0000 / 6.0000)", c.volume, c.area);
    println!("punched: vol {:.4} area {:.4}", p.volume, p.area);
    println!("expected if the hole is real: vol ≈ {:.4}  area ≈ {:.4}",
        1.0 - hole_vol,
        // top+bottom lose two 4-gon discs, gain the prism wall
        6.0 - 2.0 * (0.5 * 4.0 * 0.09 * (PI / 2.0).sin()) + 4.0 * (2.0 * 0.3 * (PI / 4.0).sin()) * 1.0);
    println!("faces: {} -> {}", cube.boundaries()[0].len(), punched.boundaries()[0].len());
    println!("carriers: {}", diag::audit_carriers(&punched));
    println!("gates: {}", monstertruck_lab::robust::diagnose(&punched).replace('\n', " | "));
    let w = io::write_step(&punched, "out/truth.step", "truth").unwrap();
    println!("step: {w}");
}
