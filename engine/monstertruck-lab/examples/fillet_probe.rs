//! Probe: how far does the rolling-ball fillet actually go?
//! Demonstrates a *topological edge selector* + panic containment.
use monstertruck::modeling::*;
use monstertruck::modeling::{FilletOptions, fillet_edges, primitive};
use std::panic::{AssertUnwindSafe, catch_unwind};

fn cube_edge_stats(shell: &Shell) -> Vec<(usize, Vector3)> {
    // (index, direction of the edge's chord) — this is how you "select by intent"
    shell
        .edge_iter()
        .map(|e| {
            let (p, q) = (e.absolute_front().point(), e.absolute_back().point());
            (q - p).normalize()
        })
        .enumerate()
        .collect()
}

fn try_group(label: &str, mut shell: Shell, idx: &[usize], r: f64) -> Option<Shell> {
    let edges: Vec<_> = shell.edge_iter().collect();
    let chosen: Vec<_> = idx.iter().filter_map(|&i| edges.get(i).cloned()).collect();
    let opts = FilletOptions::constant(r);
    let res = catch_unwind(AssertUnwindSafe(|| fillet_edges(&mut shell, &chosen, Some(&opts))));
    match res {
        Ok(Ok(())) => {
            println!("  OK   {label:<30} r={r} -> {} faces", shell.len());
            Some(shell)
        }
        Ok(Err(e)) => {
            println!("  ERR  {label:<30} r={r} -> {e}");
            None
        }
        Err(_) => {
            println!("  PANIC {label:<29} r={r} -> contained");
            None
        }
    }
}

/// The B-rep stores one `Edge` per *face-use*, so a manifold edge appears
/// twice. Filleting both panics inside the kernel: dedupe by geometric key.
fn dedupe(edges: &[monstertruck::modeling::Edge]) -> Vec<monstertruck::modeling::Edge> {
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for e in edges {
        let (p, q) = (e.absolute_front().point(), e.absolute_back().point());
        let key = |a: Point3, b: Point3| {
            let f = |x: f64| format!("{:.5}", x);
            format!("{},{},{}|{},{},{}", f(a.x), f(a.y), f(a.z), f(b.x), f(b.y), f(b.z))
        };
        let (k1, k2) = (key(p, q), key(q, p));
        if seen.contains(&k1) || seen.contains(&k2) {
            continue;
        }
        seen.push(k1);
        out.push(e.clone());
    }
    out
}

fn main() {
    let solid: Solid = primitive::cuboid(BoundingBox::from_iter([
        Point3::new(0.0, 0.0, 0.0),
        Point3::new(1.0, 1.0, 1.0),
    ]));
    let base = solid.boundaries()[0].clone();
    let dirs = cube_edge_stats(&base);
    let z_edges: Vec<usize> = dirs.iter().filter(|(_, d)| d.z.abs() > 0.9).map(|(i, _)| *i).collect();
    let x_edges: Vec<usize> = dirs.iter().filter(|(_, d)| d.x.abs() > 0.9).map(|(i, _)| *i).collect();
    println!("cube: {} edges; {} parallel to z, {} parallel to x", dirs.len(), z_edges.len(), x_edges.len());

    let _ = try_group("single edge", base.clone(), &[0], 0.1);
    let _ = try_group("4 vertical edges", base.clone(), &z_edges, 0.1);
    let _ = try_group("4 vertical edges r=0.3", base.clone(), &z_edges, 0.3);
    let _ = try_group("4 top face edges", base.clone(), &x_edges, 0.1);
    let all: Vec<usize> = (0..dirs.len()).collect();
    let _ = try_group("all 12 edges (raw)", base.clone(), &all, 0.1);

    // deduped version
    {
        let mut shell = base.clone();
        let edges = dedupe(&shell.edge_iter().collect::<Vec<_>>());
        let opts = FilletOptions::constant(0.1);
        match catch_unwind(AssertUnwindSafe(|| fillet_edges(&mut shell, &edges, Some(&opts)))) {
            Ok(Ok(())) => println!("  OK   all 12 edges (deduped) r=0.1 -> {} faces", shell.len()),
            Ok(Err(e)) => println!("  ERR  all 12 deduped -> {e}"),
            Err(_) => println!("  PANIC all 12 deduped -> contained"),
        }
    }
    let _ = try_group("8 edges (z + x)", base.clone(), &[z_edges.clone(), x_edges].concat(), 0.05);
}
