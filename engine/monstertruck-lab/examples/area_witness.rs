//! Area is orientation-independent; volume is not. Compare both across a cut.
use monstertruck_lab::{diag, parts};

fn main() {
    let base = parts::l_bracket(80.0, 50.0, 6.0, 40.0).unwrap();
    let tool = parts::through_hole_over(20.0, 3.0, 2.0, 0.0, 6.0, 16, 0.05);
    let cut = monstertruck::solid::and(&base, &tool, 1e-4).unwrap();
    println!("{:<8} {:>12} {:>12} {:>10} {:>6}", "tol", "volume", "area", "bnd", "nm");
    for tol in [0.2, 0.1, 0.05, 0.02, 0.01, 0.005] {
        let a = diag::measure(&base, tol);
        println!("base {tol:<4} {:>12.3} {:>12.3} {:>10} {:>6}", a.volume, a.area, a.boundary_half_edges, a.non_manifold_half_edges);
    }
    for tol in [0.2, 0.1, 0.05, 0.02, 0.01, 0.005] {
        let a = diag::measure(&cut, tol);
        println!("cut  {tol:<4} {:>12.3} {:>12.3} {:>10} {:>6}", a.volume, a.area, a.boundary_half_edges, a.non_manifold_half_edges);
    }
    println!("\nanalytic: cut volume ≈ {:.2}, cut area ≈ {:.2}",
        diag::ngon_prism_volume(2.0, 16, 6.1) * 0.0 + 29760.0 - diag::ngon_prism_volume(2.0, 16, 6.1),
        11888.0 + (16.0 * 2.0 * (std::f64::consts::PI/16.0).sin() * 2.0 * 6.0) - 2.0 * diag::ngon_prism_volume(2.0,16,1.0)/6.0);
}
