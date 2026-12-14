//! The 2-D stability map: boolean tolerance × tool overshoot.
//!
//! This is the experiment that changes how you write CAD code. There is no
//! "correct" tolerance — there is a *window*, and the window moves with your
//! geometry. Print the map once for your own part style and you will never
//! guess again.
//!
//! Legend:  `#` solid result   `.` error   `0` Ok-but-empty (the silent killer)
use monstertruck::modeling::*;
use monstertruck::modeling::{builder, primitive};
use monstertruck_lab::parts;

fn hole_tool(x: f64, y: f64, r: f64, z0: f64, z1: f64, div: usize) -> Solid {
    let w = primitive::circle(
        Point3::new(x + r, y, z0),
        Point3::new(x, y, z0),
        Vector3::unit_z(),
        div,
    );
    let f: Face = builder::try_attach_plane(&[w]).unwrap();
    let mut s: Solid = builder::extrude(&f, Vector3::unit_z() * (z1 - z0));
    s.not();
    s
}

fn cell(op: &str, part: &Solid, tool: &Solid, tol: f64) -> char {
    let r = match op {
        "and" => monstertruck::solid::and(part, tool, tol),
        _ => monstertruck::solid::or(part, tool, tol),
    };
    match r {
        Err(_) => '.',
        Ok(s) if s.boundaries().is_empty() => '0',
        Ok(s) => {
            let sh = &s.boundaries()[0];
            let cond = sh.shell_condition();
            if matches!(cond, monstertruck::topology::shell::ShellCondition::Oriented) {
                '#'
            } else {
                '+' // closed but not oriented
            }
        }
    }
}

fn main() {
    let part = parts::l_bracket(80.0, 50.0, 6.0, 40.0).unwrap();
    let tols = [1e-4, 2e-4, 5e-4, 1e-3, 2e-3, 5e-3, 1e-2, 3e-2, 1e-1];
    let overshoots = [0.0, 0.01, 0.05, 0.2, 1.0];

    println!("A. floor through-hole r=2, div=16   (rows: overshoot mm, cols: tol)");
    print!("   {:>9} ", "tol→");
    for t in tols {
        print!("{:>7.0e}", t);
    }
    println!();
    for ov in overshoots {
        print!("   ov={ov:<6} ", ov = format!("{ov:.2}"));
        for &tol in &tols {
            let tool = hole_tool(20.0, 3.0, 2.0, -ov, 6.0 + ov, 16);
            print!("{:>7}", cell("and", &part, &tool, tol));
        }
        println!();
    }

    println!("\nB. same, arc division 8 (coarser circles are often *more* robust)");
    print!("   {:>9} ", "tol→");
    for t in tols {
        print!("{:>7.0e}", t);
    }
    println!();
    for ov in overshoots {
        print!("   ov={ov:<6} ", ov = format!("{ov:.2}"));
        for &tol in &tols {
            let tool = hole_tool(20.0, 3.0, 2.0, -ov, 6.0 + ov, 8);
            print!("{:>7}", cell("and", &part, &tool, tol));
        }
        println!();
    }

    println!("\nC. blind hole (flat bottom inside material) r=2, div=16");
    print!("   {:>9} ", "tol→");
    for t in tols {
        print!("{:>7.0e}", t);
    }
    println!();
    for ov in [0.01, 0.05, 0.2] {
        print!("   ov={ov:<6} ", ov = format!("{ov:.2}"));
        for &tol in &tols {
            // from above the floor down to z=3, flat bottom
            let tool = hole_tool(45.0, 20.0, 2.0, 3.0, 6.0 + ov, 16);
            print!("{:>7}", cell("and", &part, &tool, tol));
        }
        println!();
    }

    println!("\nD. union boss (pad sunk 0.5 mm into the floor) r=4.5");
    print!("   {:>9} ", "tol→");
    for t in tols {
        print!("{:>7.0e}", t);
    }
    println!();
    for sink in [0.0, 0.1, 0.5, 1.0] {
        print!("   sink={sink:<5} ", sink = format!("{sink:.1}"));
        for &tol in &tols {
            let pad = parts::pin_z(40.0, 12.0, 4.5, 6.0 - sink, 14.0, 16);
            print!("{:>7}", cell("or", &part, &pad, tol));
        }
        println!();
    }
    println!("\nLegend: # oriented solid   + closed-but-unoriented   0 Ok-but-EMPTY   . error");
    println!();
    println!("READ THIS MAP LIKE A HACKER:");
    println!("  * the `#`/`+` band is your usable window. It is roughly one decade");
    println!("    wide and it MOVES with feature size, so re-measure per part.");
    println!("  * the `0` column at large tol is the silent failure: the kernel says");
    println!("    Ok and hands back solids with zero shells. Never index blindly.");
    println!("  * overshoot 0.0 is always dead. A tool face that ends exactly on a");
    println!("    target face leaves a degenerate intersection curve.");
    println!("  * bigger overshoot is not monotonically better: past ~0.2 mm the");
    println!("    tool's own seams create near-tangential intersections and it dies");
    println!("    again. Sweep, don't tune.");
}
