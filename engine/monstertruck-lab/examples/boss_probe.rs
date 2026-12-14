//! Where does the pad go? Count vertices near the pad's top cap after the union.
use monstertruck::meshing::prelude::*;
use monstertruck_lab::{geom, parts, kernel::*};

fn zcensus(s: &Solid, label: &str) {
    let m = s.triangulation(0.05).to_polygon();
    let pos = m.positions();
    let mut near = 0;
    let mut top = 0;
    let mut zmax = f64::MIN;
    for p in pos {
        if p.z > zmax { zmax = p.z; }
        let d = ((p.x - 30.0).powi(2) + (p.y - 32.0).powi(2)).sqrt();
        if d < 6.0 { near += 1; }
        if d < 6.0 && p.z > 6.5 && p.z < 11.5 { top += 1; }
    }
    println!("{label:<28} faces {:>3}  verts {:>5}  zmax {:>6.2}  near-pad {:>4}  pad-above-arm {:>4}  bbox {:?}",
        s.boundaries()[0].len(), pos.len(), zmax, near, top,
        { let b = geom::solid_bbox(s); (b.0.2, b.1.2) });
}

fn main() {
    let base = parts::l_bracket(80.0, 50.0, 6.0, 40.0).unwrap();
    let pad = parts::pin_z(30.0, 32.0, 4.5, 5.5, 11.0, 16);
    zcensus(&base, "base");
    zcensus(&pad, "pad alone");
    let got = monstertruck::solid::or(&base, &pad, 1e-4).unwrap();
    zcensus(&got, "or(base,pad)");
    // does the kernel keep the pad if it is a separate disjoint body?
    // control: the same pad on a plain 6 mm plate
    let plate = parts::plate(0.0, 0.0, 0.0, 80.0, 40.0, 6.0);
    zcensus(&plate, "plain plate");
    for (label, z0) in [("sunk 0.5", 5.5), ("flush", 6.0)] {
        let pad = parts::pin_z(30.0, 32.0, 4.5, z0, 11.0, 16);
        match monstertruck::solid::or(&plate, &pad, 1e-4) {
            Ok(s) => zcensus(&s, &format!("plate + pad {label}")),
            Err(e) => println!("plate + pad {label:<10} -> ERR {e:?}"),
        }
    }
    // does a boss that shares its base with the arm's top face survive?
    let flush = parts::pin_z(30.0, 32.0, 4.5, 6.0, 11.0, 16);
    let got2 = match monstertruck::solid::or(&base, &flush, 1e-4) { Ok(s) => s, Err(e) => { println!("or(base, pad flush) -> ERR {e:?}"); return; } };
    zcensus(&got2, "or(base, pad flush at z=6)");
    // and one that sinks in?
    let sunk = parts::pin_z(30.0, 32.0, 4.5, 5.5, 11.0, 16);
    let got3 = match monstertruck::solid::or(&base, &sunk, 1e-4) { Ok(s) => s, Err(e) => { println!("or(base, pad sunk) -> ERR {e:?}"); return; } };
    zcensus(&got3, "or(base, pad sunk 0.5)");
}
