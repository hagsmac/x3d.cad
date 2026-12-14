//! Winding-free truth: how much UP-FACING area at z=6 does the part have?
//! An L-bracket has a floor top face of 80×40 = 3200 mm².
//! A real Ø4 through-hole must remove πr² = 12.57 mm² from it.
use monstertruck_lab::{parts, kernel::*};
use monstertruck::meshing::prelude::*;

fn up_area_at(s: &Solid, z: f64, tol: f64) -> (f64, usize) {
    let mesh = s.triangulation(tol).to_polygon();
    let pos = mesh.positions();
    let mut area = 0.0;
    let mut n = 0;
    for f in mesh.face_iter() {
        for k in 1..f.len().saturating_sub(1) {
            let (a, b, c) = (pos[f[0].pos], pos[f[k].pos], pos[f[k + 1].pos]);
            if (a.z - z).abs() > 1e-4 || (b.z - z).abs() > 1e-4 || (c.z - z).abs() > 1e-4 { continue; }
            let cr = (b - a).cross(c - a);
            if cr.magnitude() < 1e-12 { continue; }
            area += 0.5 * cr.magnitude();
            n += 1;
        }
    }
    (area, n)
}

fn main() {
    let l = parts::l_bracket(80.0, 50.0, 6.0, 40.0).unwrap();
    let (a0, n0) = up_area_at(&l, 6.0, 0.02);
    println!("stock  : top face at z=6 -> {a0:.2} mm² in {n0} tris (exact 3200.00)");

    for (tag, div, over) in [("div16 ov0.05", 16usize, 0.05f64), ("div16 ov0.5", 16, 0.5), ("div8 ov0.5", 8, 0.5)] {
        let t = parts::through_hole_over(20.0, 3.0, 2.0, 0.0, 6.0, div, over);
        match monstertruck::solid::and(&l, &t, 1e-4) {
            Ok(s) => {
                let (a1, n1) = up_area_at(&s, 6.0, 0.02);
                println!("{tag:<12}: top face -> {a1:.2} mm² in {n1} tris  (removed {:.2}, a real Ø4 hole removes {:.2})",
                    a0 - a1, std::f64::consts::PI * 4.0);
            }
            Err(e) => println!("{tag:<12}: FAIL {e}"),
        }
    }
}
