//! Feature audit: does the B-rep actually contain the cylinder I cut?
use monstertruck_lab::{diag, parts, kernel::*};

fn main() {
    let base = parts::l_bracket(80.0, 50.0, 6.0, 40.0).unwrap();
    println!("base             {}", diag::audit_carriers(&base));

    let tool = parts::through_hole_over(20.0, 3.0, 2.0, 0.0, 6.0, 16, 0.05);
    println!("tool (!cyl)      {}", diag::audit_carriers(&tool));
    match monstertruck::solid::and(&base, &tool, 1e-4) {
        Ok(s) => {
            println!("base - hole      {}", diag::audit_carriers(&s));
            println!("                 faces: {} -> {}", base.boundaries()[0].len(), s.boundaries()[0].len());
        }
        Err(e) => println!("and FAIL {e}"),
    }
    // two holes
    let mut p = base.clone();
    for x in [20.0f64, 60.0] {
        let t = parts::through_hole_over(x, 3.0, 2.0, 0.0, 6.0, 16, 0.05);
        if let Ok(s) = monstertruck::solid::and(&p, &t, 1e-4) { p = s; }
    }
    println!("base - 2 holes   {}", diag::audit_carriers(&p));
    // and a cross hole
    let t = parts::hole_along_over(Point3::new(0.0, 20.0, 30.0), Vector3::unit_x(), 1.6, 6.0, 16, 0.5);
    if let Ok(s) = monstertruck::solid::and(&p, &t, 1e-4) { p = s; }
    println!("+ cross hole     {}", diag::audit_carriers(&p));
}
