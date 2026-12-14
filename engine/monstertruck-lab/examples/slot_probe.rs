//! Is the slot failing because of the stadium shape, or because of where it is?
use monstertruck_lab::{geom, parts, robust, kernel::*};
use monstertruck::modeling::{Point3, Vector3};

fn try_cut(label: &str, base: &Solid, tool: Solid, tol: f64) {
    let r = robust::contain("and", || monstertruck::solid::and(base, &tool, tol));
    match r {
        Some(Ok(s)) => println!("{label:<34} tol {tol:<7} -> faces {}", s.boundaries()[0].len()),
        Some(Err(e)) => println!("{label:<34} tol {tol:<7} -> ERR {e:?}"),
        None => println!("{label:<34} tol {tol:<7} -> PANIC"),
    }
}

fn main() {
    let bracket = parts::l_bracket(80.0, 50.0, 6.0, 40.0).unwrap();
    let plate = parts::plate(0.0, 0.0, 0.0, 80.0, 40.0, 6.0);
    // A: the tape's slot, into the wall (x=40, z 0..10)
    let slot_wall = parts::slot_over(Point3::new(40.0, 20.0, 0.0), Vector3::unit_z(), (1.0, 0.0), 18.0, 2.5, 10.0, 0.05);
    try_cut("slot in the wall", &bracket, slot_wall.clone(), 1e-4);
    // B: a plain round hole in the wall, same place
    let hole = parts::through_hole_over(40.0, 20.0, 2.5, 0.0, 10.0, 16, 0.05);
    try_cut("round hole in the wall", &bracket, hole, 1e-4);
    // C: the same slot in a plain 6 mm plate
    let slot_plate = parts::slot_over(Point3::new(40.0, 20.0, 0.0), Vector3::unit_z(), (1.0, 0.0), 18.0, 2.5, 6.0, 0.05);
    try_cut("slot in a plain plate", &plate, slot_plate, 1e-4);
    // D: bigger overshoots
    for over in [0.1, 0.25, 0.5, 1.0] {
        let t = parts::slot_over(Point3::new(40.0, 20.0, 0.0), Vector3::unit_z(), (1.0, 0.0), 18.0, 2.5, 10.0, over);
        try_cut(&format!("slot in the wall, over {over}"), &bracket, t, 1e-3);
    }
    let _ = geom::solid_bbox(&plate);
}
