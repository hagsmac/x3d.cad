use monstertruck_lab::{geom, parts, kernel::*};
fn fresh() -> Solid { parts::l_bracket(80.0, 50.0, 6.0, 40.0).unwrap() }
fn cut(p:&Solid, t:&Solid) -> Option<Solid> {
    for tol in [1e-4,2e-4,5e-4,1e-3,2e-3,5e-3] {
        if let Ok(s)=monstertruck::solid::and(p,t,tol) { if !s.boundaries().is_empty() { return Some(s);} }
    }
    None
}
fn main(){
    let ov = 0.05;
    // cross hole alone
    let t = parts::hole_along(Point3::new(-ov,20.0,30.0), Vector3::unit_x(), 1.6, 6.0, 16);
    println!("cross hole alone: {:?}", cut(&fresh(), &t).map(|s| s.boundaries()[0].len()));
    // cross hole along +X but from the *other* side, overshooting more
    for ov2 in [0.05, 0.5, 1.0] {
        let t = parts::hole_along(Point3::new(-ov2,20.0,30.0), Vector3::unit_x(), 1.6, 6.0, 16);
        println!("cross hole ov={ov2}: {:?}", cut(&fresh(), &t).map(|s| s.boundaries()[0].len()));
    }
    // slot alone
    let s = parts::slot(Point3::new(45.0,30.0,0.0), Vector3::unit_z(), (0.0,1.0), 12.0, 1.8, 6.0);
    println!("slot alone: {:?}", cut(&fresh(), &s).map(|x| x.boundaries()[0].len()));
    // slot with more overshoot
    let mut s2 = parts::slot(Point3::new(45.0,12.0,0.0), Vector3::unit_z(), (1.0,0.0), 12.0, 1.8, 6.0);
    println!("slot rotated alone: {:?}", cut(&fresh(), &s2).map(|x| x.boundaries()[0].len()));
    // chamfer alone, current tool
    let f = geom::Frame::new(Point3::new(0.0,0.0,49.0), Vector3::unit_y());
    let c = parts::chamfer_tool(&f, 1.0, 40.0);
    println!("chamfer alone: {:?}", cut(&fresh(), &c).map(|x| x.boundaries()[0].len()));
    // chamfer pushed out of both coplanar planes
    let f2 = geom::Frame::new(Point3::new(-0.3,0.0,49.3), Vector3::unit_y());
    let c2 = parts::chamfer_tool(&f2, 1.0, 40.0);
    println!("chamfer shifted (-0.3x,+0.3z): {:?}", cut(&fresh(), &c2).map(|x| x.boundaries()[0].len()));
    // two floor holes in sequence (order test)
    let mut p = fresh();
    for (i,x) in [20.0f64, 60.0].iter().enumerate() {
        let t = parts::through_hole(*x, 3.0, 2.0, 0.0, 6.0, 16);
        match cut(&p,&t) { Some(n)=>{p=n; println!("floor hole {i} ok, faces {}", p.boundaries()[0].len());}, None=>println!("floor hole {i} FAIL") }
    }
    // now cross hole on top of that
    let t = parts::hole_along(Point3::new(-0.5,20.0,30.0), Vector3::unit_x(), 1.6, 6.0, 16);
    println!("cross hole AFTER floor holes: {:?}", cut(&p,&t).map(|x| x.boundaries()[0].len()));
    let _ = s2; s2 = parts::slot(Point3::new(45.0,12.0,0.0), Vector3::unit_z(), (1.0,0.0), 12.0, 1.8, 6.0);
    let _ = s2;
}
