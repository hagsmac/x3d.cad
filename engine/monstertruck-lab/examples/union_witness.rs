//! The union that returns one shell and deletes the pad — the minimal reproduction.
//!
//! This is the control behind `x3d-bridge`'s `boss-crown` witness. Two parts, the
//! SAME pad and the SAME union call; one keeps the boss, one silently deletes it.
//! Nothing in the kernel's `Ok` distinguishes them, and the face count goes UP in
//! the failing case, so a shape-only check cannot see it.
//!
//! ```text
//!   part                        shells  faces  crown area   verdict
//!   plate 80x40x8  + pad         1      23    63.5/63.6    pad survived
//!   L-bracket      + pad         1      25     0.0/63.6    PAD DELETED
//! ```
//!
//! Run it, then read `x3d-bridge/README.md` failure mode 6.

use monstertruck_lab::kernel::*;
use monstertruck_lab::{diag, geom, parts};

fn report(label: &str, part: Solid, pad: Solid, crown_z: f64) {
    let r = pad_r(&pad);
    match monstertruck::solid::or(&part, &pad, 1e-4) {
        Ok(s) => {
            let crown = diag::projected_area(&s, 2, crown_z, 0.02);
            let expect = std::f64::consts::PI * r * r;
            println!(
                "{label:<26} shells {}  faces {:>3}  crown {:>7.3} / {:.3} mm^2  {}",
                s.boundaries().len(),
                s.boundaries()[0].len(),
                crown,
                expect,
                if (crown - expect).abs() < 0.02 * expect { "pad survived" } else { "PAD DELETED" }
            );
        }
        Err(e) => println!("{label:<26} the union returned Err: {e:?}"),
    }
}

fn pad_r(p: &Solid) -> f64 {
    let (lo, hi) = geom::solid_bbox(p);
    (hi.0 - lo.0) / 2.0
}

fn main() {
    println!("The same pad, the same union, two different parts:\n");

    // control: a plain plate. The pad is sunk 0.5 mm so no faces are coplanar.
    let plate = parts::plate(0.0, 0.0, 0.0, 80.0, 40.0, 8.0);
    let pad = parts::pin_z(60.0, 20.0, 4.5, 7.5, 14.0, 16);
    report("plate + pad", plate, pad, 14.0);

    // the failing case: the same pad on an L-bracket, standing on the arm (z=6)
    let bracket = parts::l_bracket(80.0, 50.0, 6.0, 40.0).unwrap();
    let pad = parts::pin_z(30.0, 32.0, 4.5, 5.5, 11.0, 16);
    report("L-bracket + pad", bracket, pad, 11.0);

    println!(
        "\nBoth rows are `Ok`. Both are one closed shell. Both have more faces than\n\
         they started with. Only the crown area tells them apart, which is why the\n\
         bridge measures a pad's own top plane instead of trusting the kernel."
    );
}
