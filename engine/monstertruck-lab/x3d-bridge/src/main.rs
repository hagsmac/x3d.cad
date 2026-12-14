//! # x3d-bridge — the command line
//!
//! ```text
//!   x3d-bridge profile                      the acceptance profile, as JSON
//!   x3d-bridge selftest                     the witness checking itself (must pass)
//!   x3d-bridge parse  <scene.x3d>           tape + traps, no kernel
//!   x3d-bridge inspect <scene.x3d>          bbox, census, area on six planes
//!   x3d-bridge run    <scene.x3d> [outdir]  execute, measure, emit, re-parse
//!   x3d-bridge hub    <scene.x3d> <outdir>  per-face CADFace export + genealogy + STEP
//!   x3d-bridge debug-hist <scene.x3d> [n]   z-histogram of area after n ops
//!   x3d-bridge debug-area <scene.x3d> [ax] [c]  area scan around a plane
//! ```
//!
//! Exit codes follow the Loom's convention: `0` the thing passed, `1` a contract
//! violation (the run produced something that does not satisfy its own claims),
//! `2` instrument error (bad arguments, unreadable or unparsable scene).

mod controls;
mod emit;
mod hub;
mod inspect;
mod json;
mod loom;
mod ops;
mod wf;
mod x3d;

use ops::Executor;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(|s| s.as_str()) {
        Some("profile") => println!("{}", loom::profile_json()),

        Some("selftest") => {
            let (ok, why) = wf::self_test();
            println!("wf self-test: {} - {}", if ok { "PASS" } else { "FAIL" }, why);
            if !ok {
                std::process::exit(1);
            }
        }

        Some("parse") => {
            let path = need(&args, 1, "parse <scene.x3d>");
            let bytes = read(&path);
            match x3d::parse(&bytes) {
                Ok(s) => println!("{}", x3d::scene_json(&s)),
                Err(e) => die(2, &format!("parse error: {e}")),
            }
        }

        Some("inspect") => {
            let path = need(&args, 1, "inspect <scene.x3d>");
            let mut ex = inspect::run(&path);
            println!("{}", inspect::report(&mut ex));
        }

        Some("run") => run(&args),

        Some("hub") => hub::run(&args),

        Some("debug-hist") => {
            let path = need(&args, 1, "debug-hist <scene.x3d> [nops]");
            let nops: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(99);
            let bytes = read(&path);
            let scene = match x3d::parse(&bytes) {
                Ok(s) => s,
                Err(e) => die(2, &format!("parse error: {e}")),
            };
            let mut ex = Executor::new(&scene.sha256);
            for (i, op) in scene.ops.iter().enumerate() {
                if i >= nops {
                    break;
                }
                ex.run(op);
                eprintln!("[{}] {}", op.id, op.kind);
            }
            if let Some(s) = ex.solid() {
                use monstertruck::meshing::prelude::*;
                let m = s.triangulation(0.02).to_polygon();
                let pos = m.positions();
                let mut hist: std::collections::BTreeMap<i64, (f64, usize)> = Default::default();
                for f in m.face_iter() {
                    for k in 1..f.len().saturating_sub(1) {
                        let (a, b, c) = (pos[f[0].pos], pos[f[k].pos], pos[f[k + 1].pos]);
                        let area = (b - a).cross(c - a).magnitude() / 2.0;
                        let z = (a.z + b.z + c.z) / 3.0;
                        let e = hist.entry((z * 2.0).round() as i64).or_default();
                        e.0 += area;
                        e.1 += 1;
                    }
                }
                for (z2, (area, n)) in hist {
                    eprintln!("z~{:>8.2}  area {:>12.3}  tris {:>6}", z2 as f64 / 2.0, area, n);
                }
            }
        }

        Some("debug-area") => {
            let path = need(&args, 1, "debug-area <scene.x3d> [axis] [coord]");
            let axis: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(2);
            let base = args.get(3).and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0);
            let bytes = read(&path);
            let scene = match x3d::parse(&bytes) {
                Ok(s) => s,
                Err(e) => die(2, &format!("parse error: {e}")),
            };
            let mut ex = Executor::new(&scene.sha256);
            for op in &scene.ops {
                ex.run(op);
                if let Some(s) = ex.solid() {
                    let a = monstertruck_lab::diag::audit_carriers(s);
                    eprintln!("after {}: faces={}", op.id, a.total_faces);
                    for d in [-0.05, -0.01, -0.001, -0.0001, 0.0, 0.0001, 0.001, 0.01, 0.05] {
                        let v = monstertruck_lab::diag::projected_area(s, axis, base + d, 0.02);
                        eprintln!("   axis{axis}={:+8.5}  area={:12.4}", base + d, v);
                    }
                }
            }
        }

        _ => die(2, "x3d-bridge: profile | selftest | parse | inspect | run | debug-hist | debug-area"),
    }
}

/// The whole loop in one function: read, execute, measure, emit, re-read.
fn run(args: &[String]) {
    let path = need(args, 1, "run <scene.x3d> [outdir]");
    let bytes = read(&path);
    let scene = match x3d::parse(&bytes) {
        Ok(s) => s,
        Err(e) => die(2, &format!("parse error: {e}")),
    };
    // A scene with errors in its tape must not be executed. The traps are the
    // schema check; running past them would be the "lenient validator" mistake.
    if scene.errors() > 0 {
        for t in &scene.traps {
            if t.severity == x3d::Severity::Error {
                eprintln!("  trap {} at {}: {}", t.rule, t.where_, t.detail);
            }
        }
        die(1, &format!("{} error(s) in the tape; refusing to execute", scene.errors()));
    }

    let mut ex = Executor::new(&scene.sha256);
    for op in &scene.ops {
        let t = std::time::Instant::now();
        eprintln!("[{}] {} ...", op.id, op.kind);
        ex.run(op);
        let last = ex.steps.last().unwrap();
        eprintln!(
            "    -> {} in {:.1}s  faces {}->{}  {}",
            last.status.as_str(),
            t.elapsed().as_secs_f64(),
            last.faces_before,
            last.faces_after,
            last.note
        );
    }
    ex.finish();

    let Some(solid) = ex.solid() else {
        die(1, "no solid produced");
    };
    let t_all = std::time::Instant::now();
    let m = emit::mesh(solid, 0.05);
    let bb = ops::bbox(solid);
    let e = emit::Emit {
        solid,
        ops: &scene.ops,
        steps: &ex.steps,
        block: &ex.block,
        tess: 0.05,
        probe: ex.open_probe,
        title: if scene.title.is_empty() {
            format!(
                "X3D Bridge Control Plane - {} ops, {} faces",
                scene.ops.len(),
                m.faces.len()
            )
        } else {
            format!("{} - {} faces", scene.title, m.faces.len())
        },
        bbox: bb,
        ms_total: ex.steps.iter().map(|s| s.ms).sum(),
    };
    let xml = emit::scene(&e);

    // ---- post-emit witnesses ------------------------------------------------
    // Computed BEFORE run.json is serialised: a witness the control plane cannot
    // show is a witness the reader has no reason to believe.
    let mut block = ex.block.clone();

    // controls first: if the instrument cannot reject the wrong thing, nothing
    // below it is worth reading
    let ctrls = controls::self_controls();
    for c in &ctrls {
        block.push(c.claim());
    }

    // well-formedness, checked by something that is not the writer
    let wf_claim = match wf::check(&xml) {
        Ok(n) => loom::Measured::new("x3d-bridge xml-wellformed", "1", n as f64, "elements")
            .seal("xml-wellformed"),
        Err(defects) => {
            let mut c = loom::Measured::new("x3d-bridge xml-wellformed", "1", 0.0, "elements")
                .expecting(1.0, 0.0)
                .seal("xml-wellformed");
            c.detail = Some(format!(
                "{} defect(s): {}",
                defects.len(),
                defects.iter().take(3).map(|d| d.to_string()).collect::<Vec<_>>().join("; ")
            ));
            c
        }
    };
    block.push(wf_claim);

    // does the loop close? re-read our own output with our own reader
    let n_expected = scene.ops.len();
    let (closed, nops, traps) = match x3d::parse(xml.as_bytes()) {
        Ok(sc) => (sc.ops.len() == n_expected && sc.errors() == 0, sc.ops.len(), sc.errors()),
        Err(_) => (false, 0, usize::MAX),
    };
    let parse_claim = if closed {
        loom::Measured::new("x3d-bridge re-parse", "1", nops as f64, "ops")
            .expecting(n_expected as f64, 0.0)
            .seal("emit-parse")
    } else {
        let mut c = loom::Measured::new("x3d-bridge re-parse", "1", nops as f64, "ops")
            .expecting(n_expected as f64, 0.0)
            .seal("emit-parse");
        c.detail = Some(format!("re-parse saw {nops} of {n_expected} ops, {traps} errors"));
        c
    };
    block.push(parse_claim);

    let e2 = emit::Emit { block: &block, ..e };
    let j = emit::run_json(&e2, &m);

    // ---- the gate ---------------------------------------------------------
    let gate = controls::accept(&block, controls::REQUIRED);
    let ctrl_failed = ctrls.iter().filter(|c| !c.refused).count();
    if let Err(refusals) = &gate {
        for (what, code) in refusals {
            eprintln!("  REFUSED {}: {what}", code.code());
        }
    }

    let Some(dir) = args.get(2).cloned() else {
        println!("{}", j);
        if gate.is_err() {
            std::process::exit(1);
        }
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    if let Err(err) = std::fs::create_dir_all(&dir) {
        die(2, &format!("cannot create {}: {err}", dir.display()));
    }
    let artifacts: [(&str, String); 4] = [
        ("bridge.x3d", xml.clone()),
        ("run.json", j.clone()),
        ("loom.json", block.to_json()),
        ("mesh.json", emit::mesh_json(&m)),
    ];
    for (name, body) in &artifacts {
        if let Err(err) = std::fs::write(dir.join(name), body) {
            die(2, &format!("cannot write {name}: {err}"));
        }
    }
    println!("{}", j);
    eprintln!(
        "wrote {} ({} bytes) + run.json + loom.json + mesh.json in {:.1} ms; loop closed = {}",
        dir.join("bridge.x3d").display(),
        xml.len(),
        t_all.elapsed().as_secs_f64() * 1e3,
        closed
    );
    if let Err(refusals) = gate {
        let n = refusals.len();
        eprintln!(
            "GATE FAILED: {n} refusal(s). The artefact was written so you can inspect it, \
             but this run is NOT green."
        );
        if ctrl_failed > 0 {
            eprintln!(
                "  {ctrl_failed} control(s) were not refused: the instrument itself is suspect, \
                 read those rows first"
            );
        }
        std::process::exit(1);
    }
}

fn need(args: &[String], i: usize, usage: &str) -> String {
    match args.get(i) {
        Some(s) => s.clone(),
        None => die(2, &format!("usage: x3d-bridge {usage}")),
    }
}

fn read(path: &str) -> Vec<u8> {
    match std::fs::read(path) {
        Ok(b) => b,
        Err(e) => die(2, &format!("cannot read {path}: {e}")),
    }
}

fn die(code: i32, msg: &str) -> ! {
    eprintln!("{msg}");
    std::process::exit(code)
}
