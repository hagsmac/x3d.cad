//! The slot fails as a stadium profile. What *does* work?
//! A rectangle pocket + two end holes = the same manufacturable slot, built from
//! features the kernel can actually intersect.
use monstertruck_lab::{geom, parts, robust, kernel::*};

fn main() {
    let mut p = parts::l_bracket(80.0, 50.0, 6.0, 40.0).unwrap();
    let rungs = robust::SWEEP_RUNGS;
    let overs = [0.05, 0.1, 0.25, 0.5, 1.0];

    // slot centre (45, 30), along +y, overall length 12, half-width r=1.8
    let (cx, cy, len, r) = (45.0f64, 30.0f64, 12.0f64, 1.8f64);
    let straight = len - 2.0 * r;

    // 1. rectangular pocket covering the straight section
    let step = robust::cut_retrying(
        &p,
        |o| {
            let frame = geom::xy();
            let prof = [
                (cx - r, cy - straight / 2.0),
                (cx + r, cy - straight / 2.0),
                (cx + r, cy + straight / 2.0),
                (cx - r, cy + straight / 2.0),
            ];
            let mut t = geom::extrude_polygon(&frame, &prof, 6.0 + 2.0 * o).unwrap();
            t = geom::at(&t, -Vector3::unit_z() * o);
            t.not();
            t
        },
        &overs,
        &rungs,
    );
    match step {
        Some((n, o, tol)) => {
            p = n;
            println!("pocket      OK over={o} tol={tol} faces={}", p.boundaries()[0].len());
        }
        None => println!("pocket      FAIL"),
    }

    // 2. the two end holes (overlapping the pocket by r on each side)
    for (i, cy2) in [cy + straight / 2.0, cy - straight / 2.0].iter().enumerate() {
        let step = robust::cut_retrying(
            &p,
            |o| parts::through_hole_over(cx, *cy2, r, 0.0, 6.0, 16, o),
            &overs,
            &rungs,
        );
        match step {
            Some((n, o, tol)) => {
                p = n;
                println!("end hole {i}  OK over={o} tol={tol} faces={}", p.boundaries()[0].len());
            }
            None => println!("end hole {i}  FAIL"),
        }
    }

    println!("\nverdict: {}", robust::diagnose(&p).trim_end());
    let m = monstertruck_lab::diag::measure(&p, 0.05);
    println!("{}", monstertruck_lab::diag::mass_line("slot-as-3-cuts", &m));
}
