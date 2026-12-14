use monstertruck_lab::{parts, kernel::*};
fn fresh() -> Solid { parts::l_bracket(80.0, 50.0, 6.0, 40.0).unwrap() }
fn cut(p:&Solid, t:&Solid) -> Option<usize> {
    for tol in [1e-4,2e-4,5e-4,1e-3,2e-3,5e-3,1e-2] {
        if let Ok(s)=monstertruck::solid::and(p,t,tol) { if !s.boundaries().is_empty() { return Some(s.boundaries()[0].len()); } }
    }
    None
}
fn main(){
    // Case 1: top outer edge of upright, runs along Y at (x=0, z=wall)
    for over in [0.1, 0.3, 0.5] {
        let t = parts::edge_chamfer(Point3::new(0.0,20.0,40.0), Vector3::unit_x(), -Vector3::unit_z(), 1.0, 40.0, over);
        println!("upright top outer edge over={over}: {:?}", cut(&fresh(), &t));
    }
    // Case 2: free end of the floor, runs along Y at (x=arm, z=thick) -> keep-corner faces +x,+z
    for over in [0.1, 0.3, 0.5] {
        let t = parts::edge_chamfer(Point3::new(80.0,20.0,6.0), -Vector3::unit_x(), -Vector3::unit_z(), 1.0, 40.0, over);
        println!("floor free end over={over}: {:?}", cut(&fresh(), &t));
    }
    // Case 3: corner where the two legs meet, runs along Y at (x=thick, z=thick), inner corner
    for over in [0.1, 0.5] {
        let t = parts::edge_chamfer(Point3::new(6.0,20.0,6.0), -Vector3::unit_x(), -Vector3::unit_z(), 1.0, 40.0, over);
        println!("inner corner over={over}: {:?}", cut(&fresh(), &t));
    }
    // Case 4: chamfer an *edge of a cube* (control experiment)
    let cube: Solid = monstertruck::modeling::primitive::cuboid(monstertruck::modeling::BoundingBox::from_iter([
        Point3::new(0.0,0.0,0.0), Point3::new(20.0,20.0,20.0)]));
    for over in [0.1, 0.5] {
        let t = parts::edge_chamfer(Point3::new(20.0,10.0,20.0), -Vector3::unit_x(), -Vector3::unit_z(), 2.0, 20.0, over);
        println!("cube edge over={over}: {:?}", cut(&cube, &t));
    }
}
