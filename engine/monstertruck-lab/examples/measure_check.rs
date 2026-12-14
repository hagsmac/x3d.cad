//! Validate the measurement code against shapes with known volumes.
use monstertruck_lab::{boxed, diag, parts};
use std::f64::consts::PI;

fn main() {
    let b = boxed((0.0, 0.0, 0.0), (10.0, 20.0, 30.0));
    println!("box 10x20x30      exact {:>10.3}   measured {:>10.3}", 6000.0, diag::measure(&b, 0.05).volume);
    println!("                  {}", diag::mass_line("box", &diag::measure(&b, 0.05)));

    let c = parts::pin_z(0.0, 0.0, 2.0, 0.0, 6.0, 16);
    let exact = PI * 4.0 * 6.0;
    for tol in [0.1, 0.05, 0.01] {
        println!("cyl r2 h6 tol={tol:<5} exact {exact:>10.3}   measured {:>10.3}", diag::measure(&c, tol).volume);
    }
    let l = parts::l_bracket(80.0, 50.0, 6.0, 40.0).unwrap();
    let exact_l = 80.0 * 6.0 * 40.0 + 44.0 * 6.0 * 40.0;
    println!("L bracket         exact {exact_l:>10.3}   measured {:>10.3}", diag::measure(&l, 0.05).volume);
    println!("                  {}", diag::mass_line("L", &diag::measure(&l, 0.05)));
}
