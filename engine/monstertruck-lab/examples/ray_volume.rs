//! Ray-parity volume vs the divergence theorem, on shapes whose answer we know.
use monstertruck_lab::{boxed, diag, parts};

fn main() {
    println!("{:>34} {:>12} {:>12} {:>12}", "shape", "exact", "divergence", "ray-parity");

    let b = boxed((0.0, 0.0, 0.0), (10.0, 20.0, 30.0));
    println!("{:>34} {:>12.3} {:>12.3} {:>12.3}", "box 10x20x30", 6000.0,
        diag::measure(&b, 0.05).volume, diag::volume_by_rays(&b, 0.05, 96));

    let c = parts::pin_z(0.0, 0.0, 2.0, 0.0, 6.0, 16);
    println!("{:>34} {:>12.3} {:>12.3} {:>12.3}", "16-gon prism r2 h6", diag::ngon_prism_volume(2.0,16,6.0),
        diag::measure(&c, 0.05).volume, diag::volume_by_rays(&c, 0.05, 96));

    let l = parts::l_bracket(80.0, 50.0, 6.0, 40.0).unwrap();
    println!("{:>34} {:>12.3} {:>12.3} {:>12.3}", "L bracket", 29760.0,
        diag::measure(&l, 0.05).volume, diag::volume_by_rays(&l, 0.05, 128));

    // the killer: L bracket - Ø4 hole. analytic removal = 16-gon prism
    let t = parts::through_hole_over(20.0, 3.0, 2.0, 0.0, 6.0, 16, 0.05);
    let cut = monstertruck::solid::and(&l, &t, 1e-4).unwrap();
    let expect = 29760.0 - diag::ngon_prism_volume(2.0, 16, 6.0);
    println!("{:>34} {:>12.3} {:>12.3} {:>12.3}", "L - Ø4 hole", expect,
        diag::measure(&cut, 0.05).volume, diag::volume_by_rays(&cut, 0.05, 128));

    // the kernel's own doctest case: unit cube punched by a 4-gon r=0.3 prism
    use monstertruck::modeling::*;
    let cube: Solid = primitive::cuboid(BoundingBox::from_iter([
        Point3::new(-0.5, -0.5, 0.0), Point3::new(0.5, 0.5, 1.0)]));
    let seed = builder::vertex(Point3::new(0.3, 0.0, -0.1));
    let rim = builder::revolve(&seed, Point3::new(0.0, 0.0, -0.1), Vector3::unit_z(), builder::SweepAngle::Closed, 4);
    let cap = builder::try_attach_plane(&[rim]).unwrap();
    let mut cyl: Solid = builder::extrude(&cap, Vector3::unit_z() * 1.2);
    cyl.not();
    let punched = monstertruck::solid::and(&cube, &cyl, 0.05).unwrap();
    println!("{:>34} {:>12.3} {:>12.3} {:>12.3}", "doctest cube - 4gon(r0.3)", 1.0 - 0.18,
        diag::measure(&punched, 0.01).volume, diag::volume_by_rays(&punched, 0.01, 128));
}
