//! `and(a, !b)` versus `difference(a, b)`: does either actually subtract?
use monstertruck_lab::kernel::Solid;
use monstertruck_lab::{diag, parts};

fn vol(p: &Solid) -> f64 { diag::measure(p, 0.05).volume }

fn main() {
    let base = parts::l_bracket(80.0, 50.0, 6.0, 40.0).unwrap();
    let v0 = vol(&base);
    println!("base vol {v0:.2}\n");

    // tool WITHOUT inversion (difference() wants a plain solid)
    let tool = parts::pin_z(20.0, 3.0, 2.0, -0.05, 6.05, 16);
    let expected_removal = diag::ngon_prism_volume(2.0, 16, 6.1) - 0.0;
    println!("expected removal ≈ {expected_removal:.2} (plus overshoot slivers)\n");

    for tol in [1e-4, 5e-4, 1e-3, 5e-3, 1e-2] {
        print!("difference tol={tol:<8} ");
        match monstruck_difference(&base, &tool, tol) {
            Some(s) => println!("ok faces={:<4} vol={:.2} (Δ={:+.2})", s.boundaries()[0].len(), vol(&s), vol(&s) - v0),
            None => println!("FAIL"),
        }
    }
    println!();
    let mut inverted = tool.clone();
    inverted.not();
    for tol in [1e-4, 5e-4, 1e-3, 5e-3, 1e-2] {
        print!("and(!tool) tol={tol:<8} ");
        match monstertruck::solid::and(&base, &inverted, tol) {
            Ok(s) if s.boundaries().is_empty() => println!("EMPTY"),
            Ok(s) => println!("ok faces={:<4} vol={:.2} (Δ={:+.2})", s.boundaries()[0].len(), vol(&s), vol(&s) - v0),
            Err(e) => println!("FAIL {e}"),
        }
    }
}

fn monstruck_difference(a: &Solid, b: &Solid, tol: f64) -> Option<Solid> {
    match monstertruck::solid::difference(a, b, tol) {
        Ok(s) if s.boundaries().is_empty() => None,
        Ok(s) => Some(s),
        Err(_) => None,
    }
}
