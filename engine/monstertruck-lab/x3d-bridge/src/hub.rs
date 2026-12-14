//! # hub — B-rep faces out to X3D `CADFace`, with face genealogy
//!
//! `x3d-bridge hub <scene.x3d> <outdir>` runs the tape one op at a time and,
//! after every op, fingerprints each B-rep face by its **carrier** (the
//! kernel's deterministic content hash of the underlying surface). The final
//! solid is then tessellated **face by face**, so each exact face can become
//! one X3D `CADFace`, carrying:
//!
//! * a persistent name (`kind:hash`, with `#k` when faces share a carrier),
//! * the op that gave birth to its carrier, and the ops that changed its area,
//! * its neighbours across shared B-rep edges (the face adjacency graph).
//!
//! Why carriers and not face indices: face order is not stable across a
//! boolean, but a cut does not change the plane or cylinder a face lies on.
//! Naming faces by carrier is the cheapest honest answer to CAD's
//! "topological naming problem" -- it survives cuts, it breaks (visibly) when
//! two faces share one carrier, and the `#k` suffix says where it broke.
//!
//! Output: `faces.json` (per-face meshes + genealogy + adjacency) and
//! `part.step` (the exact solid, AP214, from the lab's writer).

use std::collections::HashMap;
use std::fmt::Write as _;

use monstertruck::core::DeterministicContentHash;
use monstertruck::meshing::prelude::*;
use monstertruck::modeling::{Solid, Surface};

use crate::ops::Executor;
use crate::x3d;

fn kind(s: &Surface) -> &'static str {
    match s {
        Surface::Plane(_) => "plane",
        Surface::BsplineSurface(_) => "bspline",
        Surface::NurbsSurface(_) => "nurbs",
        Surface::RevolutionSurface(_) => "revolution",
        Surface::TsplineSurface(_) => "tspline",
        Surface::SphericalSurface(_) => "sphere",
        Surface::ToroidalSurface(_) => "torus",
    }
}

/// One face, tessellated on its own and welded within itself.
struct FaceMesh {
    pos: Vec<[f64; 3]>,
    tri: Vec<[u32; 3]>,
    area: f64,
}

fn face_meshes(solid: &Solid, tol: f64) -> Vec<FaceMesh> {
    let ms = solid.triangulation(tol);
    let mut out = Vec::new();
    for f in ms.face_iter() {
        let mut fm = FaceMesh { pos: Vec::new(), tri: Vec::new(), area: 0.0 };
        if let Some(poly) = f.surface() {
            let raw = poly.positions();
            let q = 1e-6_f64;
            let mut weld: HashMap<(i64, i64, i64), u32> = HashMap::new();
            let mut canon = |p: [f64; 3], pos: &mut Vec<[f64; 3]>| -> u32 {
                let k = ((p[0] / q).round() as i64, (p[1] / q).round() as i64, (p[2] / q).round() as i64);
                *weld.entry(k).or_insert_with(|| {
                    pos.push(p);
                    (pos.len() - 1) as u32
                })
            };
            for poly_face in poly.face_iter() {
                let mut idx: Vec<u32> = poly_face
                    .iter()
                    .map(|v| {
                        let p = raw[v.pos];
                        canon([p.x, p.y, p.z], &mut fm.pos)
                    })
                    .collect();
                if !f.orientation() {
                    idx.reverse();
                }
                for k in 1..idx.len().saturating_sub(1) {
                    let t = [idx[0], idx[k], idx[k + 1]];
                    if t[0] == t[1] || t[1] == t[2] || t[0] == t[2] {
                        continue;
                    }
                    let (a, b, c) = (fm.pos[t[0] as usize], fm.pos[t[1] as usize], fm.pos[t[2] as usize]);
                    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
                    let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
                    fm.area += 0.5 * (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                    fm.tri.push(t);
                }
            }
        }
        out.push(fm);
    }
    out
}

/// `(carrier hash, kind)` for every face, in face order.
fn carriers(solid: &Solid) -> Vec<(u64, &'static str)> {
    solid.face_iter().map(|f| (f.surface().content_hash64(), kind(&f.surface()))).collect()
}

fn n6(x: f64) -> String {
    let r = (x * 1e4).round() / 1e4;
    if r == 0.0 { "0".into() } else { format!("{r}") }
}

pub fn run(args: &[String]) {
    let path = args.get(1).cloned().unwrap_or_else(|| {
        eprintln!("usage: x3d-bridge hub <scene.x3d> <outdir>");
        std::process::exit(2)
    });
    let dir = std::path::PathBuf::from(args.get(2).cloned().unwrap_or_else(|| "hub-out".into()));
    let bytes = std::fs::read(&path).unwrap_or_else(|e| {
        eprintln!("cannot read {path}: {e}");
        std::process::exit(2)
    });
    let scene = x3d::parse(&bytes).unwrap_or_else(|e| {
        eprintln!("parse error: {e}");
        std::process::exit(2)
    });

    let mut ex = Executor::new(&scene.sha256);
    // per step: op id, kind, ok, faces, census, and (hash -> summed area)
    let mut timeline = String::from("[");
    let mut birth: HashMap<u64, usize> = HashMap::new();
    let mut touched: HashMap<u64, Vec<usize>> = HashMap::new();
    let mut prev_area: HashMap<u64, f64> = HashMap::new();
    for (i, op) in scene.ops.iter().enumerate() {
        let ok = ex.run(op);
        let mut census: std::collections::BTreeMap<&str, usize> = Default::default();
        let mut area_by: HashMap<u64, f64> = HashMap::new();
        let mut nf = 0;
        if let Some(s) = ex.solid() {
            let cs = carriers(s);
            let fm = face_meshes(s, 0.1);
            nf = cs.len();
            for ((h, k), m) in cs.iter().zip(fm.iter()) {
                *census.entry(k).or_default() += 1;
                *area_by.entry(*h).or_default() += m.area;
            }
        }
        let mut born = 0;
        let mut changed = 0;
        for (h, a) in &area_by {
            match prev_area.get(h) {
                None => {
                    birth.entry(*h).or_insert(i);
                    born += 1;
                }
                Some(p) if (p - a).abs() > 1e-6 * p.abs().max(1.0) => {
                    touched.entry(*h).or_default().push(i);
                    changed += 1;
                }
                _ => {}
            }
        }
        let consumed = prev_area.keys().filter(|h| !area_by.contains_key(h)).count();
        prev_area = area_by;
        let cen: Vec<String> = census.iter().map(|(k, v)| format!("\"{k}\":{v}")).collect();
        if i > 0 {
            timeline.push(',');
        }
        let _ = write!(
            timeline,
            "{{\"i\":{i},\"op\":\"{}\",\"kind\":\"{}\",\"ok\":{ok},\"faces\":{nf},\"born\":{born},\"changed\":{changed},\"consumed\":{consumed},\"census\":{{{}}}}}",
            op.id, op.kind, cen.join(",")
        );
        eprintln!("[{i}] {} {} ok={ok} faces={nf} born={born} changed={changed} consumed={consumed}", op.id, op.kind);
    }
    timeline.push(']');

    let Some(s) = ex.solid() else {
        eprintln!("no solid after the tape");
        std::process::exit(1)
    };

    // adjacency across shared B-rep edges
    let mut edge_faces: HashMap<_, Vec<usize>> = HashMap::new();
    for (fi, f) in s.face_iter().enumerate() {
        for w in f.boundaries() {
            for e in w.edge_iter() {
                edge_faces.entry(e.id()).or_default().push(fi);
            }
        }
    }
    let mut adj: std::collections::BTreeMap<(usize, usize), usize> = Default::default();
    for fs in edge_faces.values() {
        for a in 0..fs.len() {
            for b in a + 1..fs.len() {
                let (x, y) = (fs[a].min(fs[b]), fs[a].max(fs[b]));
                if x != y {
                    *adj.entry((x, y)).or_default() += 1;
                }
            }
        }
    }
    let loops: Vec<usize> = s.face_iter().map(|f| f.boundaries().len()).collect();

    let cs = carriers(s);
    let fm = face_meshes(s, 0.02);
    let mut seen: HashMap<u64, usize> = HashMap::new();
    let mut faces = String::from("[");
    for (i, ((h, k), m)) in cs.iter().zip(fm.iter()).enumerate() {
        let n = seen.entry(*h).or_insert(0);
        *n += 1;
        let name = if *n == 1 { format!("{k}:{h:016x}") } else { format!("{k}:{h:016x}#{n}") };
        let pos: Vec<String> = m.pos.iter().map(|p| format!("{},{},{}", n6(p[0]), n6(p[1]), n6(p[2]))).collect();
        let tri: Vec<String> = m.tri.iter().map(|t| format!("{},{},{}", t[0], t[1], t[2])).collect();
        let tch: Vec<String> = touched.get(h).map(|v| v.iter().map(|x| x.to_string()).collect()).unwrap_or_default();
        if i > 0 {
            faces.push(',');
        }
        let _ = write!(
            faces,
            "{{\"i\":{i},\"name\":\"{name}\",\"kind\":\"{k}\",\"carrier\":\"{h:016x}\",\"born\":{},\"touched\":[{}],\"loops\":{},\"area\":{},\"pos\":[{}],\"tri\":[{}]}}",
            birth.get(h).map(|b| b.to_string()).unwrap_or("null".into()),
            tch.join(","),
            loops[i],
            n6(m.area),
            pos.join(","),
            tri.join(",")
        );
    }
    faces.push(']');
    let adj_s: Vec<String> = adj.iter().map(|((a, b), n)| format!("[{a},{b},{n}]")).collect();

    let _ = std::fs::create_dir_all(&dir);
    let step = monstertruck_lab::io::write_step(s, dir.join("part.step"), "part");
    let step_note = match &step {
        Ok(w) => format!("{{\"path\":\"part.step\",\"bytes\":{},\"notes\":\"{}\"}}", w.bytes, w.notes.join("; ").replace('"', "'")),
        Err(e) => format!("{{\"error\":\"{}\"}}", e.replace('"', "'")),
    };
    let body = format!(
        "{{\"schema\":\"x3d.cad.hub/1\",\"subject\":\"{}\",\"title\":\"{}\",\"edges\":{},\"timeline\":{timeline},\"adjacency\":[{}],\"step\":{step_note},\"faces\":{faces}}}",
        scene.sha256,
        scene.title.replace('"', "'"),
        edge_faces.len(),
        adj_s.join(",")
    );
    if let Err(e) = std::fs::write(dir.join("faces.json"), body) {
        eprintln!("cannot write faces.json: {e}");
        std::process::exit(2)
    }
    eprintln!("hub: {} faces, {} edges, {} adjacencies -> {}", cs.len(), edge_faces.len(), adj.len(), dir.display());
}
