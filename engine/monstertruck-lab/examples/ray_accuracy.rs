use monstertruck_lab::{boxed, diag, parts};
fn main() {
    let l = parts::l_bracket(80.0, 50.0, 6.0, 40.0).unwrap();
    let t = parts::through_hole_over(20.0, 3.0, 2.0, 0.0, 6.0, 16, 0.05);
    let cut = monstertruck::solid::and(&l, &t, 1e-4).unwrap();
    let b = boxed((0.0,0.0,0.0),(10.0,20.0,30.0));
    println!("{:>6} {:>12} {:>12} {:>12}", "grid", "box(6000)", "L(29760)", "L-hole(29686.5)");
    for g in [64, 128, 256, 384] {
        println!("{:>6} {:>12.1} {:>12.1} {:>12.1}", g,
            diag::volume_by_rays(&b, 0.05, g),
            diag::volume_by_rays(&l, 0.05, g),
            diag::volume_by_rays(&cut, 0.05, g));
    }
}
