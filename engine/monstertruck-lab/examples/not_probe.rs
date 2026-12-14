//! Does `.not()` actually invert? Does `and` subtract? Measure volumes.
use monstertruck_lab::{diag, parts, kernel::*};

fn vol(p: &Solid) -> f64 { diag::measure(p, 0.05).volume }
fn cond(p: &Solid) -> String { format!("{:?}", p.boundaries()[0].shell_condition()) }

fn main() {
    let base = parts::l_bracket(80.0, 50.0, 6.0, 40.0).unwrap();
    println!("base: vol={:.2} cond={}", vol(&base), cond(&base));

    // A. cylinder tool, before/after not()
    let mut cyl = parts::pin_z(20.0, 3.0, 2.0, -0.05, 6.05, 16);
    println!("cyl  before not: vol={:.2} cond={}", vol(&cyl), cond(&cyl));
    cyl.not();
    println!("cyl  after  not: vol={:.2} cond={}", vol(&cyl), cond(&cyl));
    match monstertruck::solid::and(&base, &cyl, 1e-4) {
        Ok(s) => println!("  and(base, !cyl) -> faces={} vol={:.2} (base - hole should be ~29675)",
            s.boundaries()[0].len(), vol(&s)),
        Err(e) => println!("  and FAIL {e}"),
    }

    // B. box tool
    let mut bx = monstertruck_lab::boxed((40.0, 20.0, -0.05), (43.6, 28.4, 6.05));
    println!("box  before not: vol={:.2} cond={}", vol(&bx), cond(&bx));
    bx.not();
    println!("box  after  not: vol={:.2} cond={}", vol(&bx), cond(&bx));
    match monstertruck::solid::and(&base, &bx, 1e-4) {
        Ok(s) => println!("  and(base, !box) -> faces={} vol={:.2}", s.boundaries()[0].len(), vol(&s)),
        Err(e) => println!("  and FAIL {e}"),
    }
    // C. box tool built by profile extrusion
    let prof = [(40.0, 20.0), (43.6, 20.0), (43.6, 28.4), (40.0, 28.4)];
    let mut px = monstertruck_lab::geom::extrude_polygon(&monstertruck_lab::geom::xy(), &prof, 6.1).unwrap();
    px = monstertruck_lab::geom::at(&px, -Vector3::unit_z() * 0.05);
    println!("prof before not: vol={:.2} cond={}", vol(&px), cond(&px));
    px.not();
    println!("prof after  not: vol={:.2} cond={}", vol(&px), cond(&px));
    match monstertruck::solid::and(&base, &px, 1e-4) {
        Ok(s) => println!("  and(base, !prof) -> faces={} vol={:.2}", s.boundaries()[0].len(), vol(&s)),
        Err(e) => println!("  and FAIL {e}"),
    }
}
