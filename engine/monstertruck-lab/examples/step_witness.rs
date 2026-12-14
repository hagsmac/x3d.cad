//! The B-rep vs the tessellator: which one is lying? Ask the STEP file.
use monstertruck_lab::{io, parts};

fn main() {
    let base = parts::l_bracket(80.0, 50.0, 6.0, 40.0).unwrap();
    let before = io::write_step(&base, "/tmp/w_before.step", "before").unwrap();
    println!("base: {before}");

    let tool = parts::through_hole_over(20.0, 3.0, 2.0, 0.0, 6.0, 16, 0.05);
    let s = monstertruck::solid::and(&base, &tool, 1e-4).unwrap();
    let after = io::write_step(&s, "/tmp/w_after.step", "after").unwrap();
    println!("cut:  {after}");
    println!("faces {} -> {}", base.boundaries()[0].len(), s.boundaries()[0].len());

    for (tag, path) in [("before", "/tmp/w_before.step"), ("after", "/tmp/w_after.step")] {
        let t = std::fs::read_to_string(path).unwrap();
        let count = |needle: &str| t.matches(needle).count();
        println!(
            "{tag:<7} ADVANCED_FACE={:<4} CIRCLE={:<4} CYLINDRICAL={:<3} PLANE={:<3} B_SPLINE_SURF={:<3} SEAM?={}",
            count("ADVANCED_FACE"),
            count("CIRCLE("),
            count("CYLINDRICAL_SURFACE"),
            count("PLANE("),
            count("B_SPLINE_SURFACE"),
            count("SEAM_CURVE") + t.matches("CURVE_STYLE").count() * 0
        );
    }
}
