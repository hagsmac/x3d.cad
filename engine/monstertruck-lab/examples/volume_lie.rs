//! Does a "successful" cut actually remove material? Measure, don't assume.
use monstertruck_lab::{diag, geom, parts, robust, kernel::*};

fn vol(p: &Solid) -> f64 { diag::measure(p, 0.05).volume }

fn main() {
    let base = parts::l_bracket(80.0, 50.0, 6.0, 40.0).unwrap();
    println!("base volume            {:.2} mm³", vol(&base));

    // 1. plain box tool through the floor
    for o in [0.05, 0.5] {
        let mut t = monstertruck_lab::boxed((40.0, 20.0, -o), (43.6, 28.4, 6.0 + o));
        t.not();
        let (r, trace) = robust::ladder(robust::Op::And, &base, &t, &robust::SWEEP_RUNGS);
        match r {
            Some((s, tol)) => println!("box cut o={o:<5} tol={tol:<8} faces={:<4} volume={:.2} (Δ={:+.2})",
                s.boundaries()[0].len(), vol(&s), vol(&s) - vol(&base)),
            None => println!("box cut o={o:<5} FAIL ({:?})", trace.iter().map(|a| a.err.clone()).flatten().next()),
        }
    }

    // 2. profile-extruded rectangle tool (what the slot used)
    for o in [0.05, 0.5] {
        let prof = [(40.0, 20.0), (43.6, 20.0), (43.6, 28.4), (40.0, 28.4)];
        let mut t = geom::extrude_polygon(&geom::xy(), &prof, 6.0 + 2.0 * o).unwrap();
        t = geom::at(&t, -Vector3::unit_z() * o);
        t.not();
        println!("  tool bbox {:?}", geom::solid_bbox(&t));
        let (r, _) = robust::ladder(robust::Op::And, &base, &t, &robust::SWEEP_RUNGS);
        match r {
            Some((s, tol)) => println!("profile cut o={o:<5} tol={tol:<8} faces={:<4} volume={:.2} (Δ={:+.2})",
                s.boundaries()[0].len(), vol(&s), vol(&s) - vol(&base)),
            None => println!("profile cut o={o:<5} FAIL"),
        }
    }
}
