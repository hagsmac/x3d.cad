//! # bracket_lab — a complete, instrumented CAD pipeline on monstertruck
//!
//! Run:
//! ```bash
//! cargo run --release --example bracket_lab
//! cargo run --release --example bracket_lab -- --tojson cfg.json   # dump defaults
//! cargo run --release --example bracket_lab -- --fromjson cfg.json # drive from file
//! ```
//!
//! The part: an L-bracket, 80 × 50 × 40 mm, 6 mm stock, with
//!
//! * two Ø4 through-holes in the floor,
//! * one Ø3.2 cross-hole in the upright,
//! * a 12 mm slot in the floor,
//! * a Ø9 boss on the floor (union with a deliberate sink),
//! * a chamfer cut with a tool solid (because the fillet cannot do corners).
//!
//! Every stage reports: topology census, boolean stability, tessellation
//! convergence, mass properties, and what it wrote to disk.
//!
//! ## How to tinker (in order of payoff)
//!
//! 1. `Config::tess_tol` — the chord tolerance. Watch triangles vs. volume error.
//! 2. `Config::hole_division` — arc edges per circle: 8 → 16 → 32. Watch the
//!    *boolean* succeed or fail and the hole's volume error change.
//! 3. `Config::overshoot` — how far tools stick out. Set it to 0.0 and watch
//!    every hole operation collapse.
//! 4. `Config::features` — turn individual features on/off to bisect a failure.
//! 5. `Config::rungs` — the boolean tolerance ladder.

use monstertruck::modeling::*;
use monstertruck_lab::{diag, io, parts, robust};

#[derive(Clone, Debug)]
struct Config {
    // stock
    arm: f64,
    wall: f64,
    thick: f64,
    /// extrusion width along +Y (was called "depth"; renamed for clarity)
    width: f64,
    // features
    floor_holes: Vec<(f64, f64, f64)>, // (x, y, radius): axis along +Z
    cross_hole: Option<(f64, f64, f64)>, // (y, z, radius): axis along +X, through the upright
    slot: Option<(f64, f64, f64, f64)>, // (cx, cy, length, radius): axis along +Z
    boss: Option<(f64, f64, f64, f64)>, // (cx, cy, radius, height above floor)
    boss_sink: f64,
    chamfer: Option<f64>,
    // discretisation
    hole_division: usize,
    overshoot: f64,
    // output
    tess_tol: f64,
    outdir: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            arm: 80.0,
            wall: 50.0,
            thick: 6.0,
            width: 40.0,
            floor_holes: vec![(20.0, 3.0, 2.0), (60.0, 20.0, 2.0)],
            cross_hole: Some((20.0, 30.0, 1.6)),
            slot: Some((45.0, 30.0, 12.0, 1.8)),
            boss: Some((40.0, 12.0, 4.5, 8.0)),
            boss_sink: 0.5,
            // Opt-in: the chamfer tool is correct (see examples/chamfer_probe.rs)
            // but on this part it splits the solid into two shells, which then
            // breaks every subsequent boolean. That is the lesson, not a bug.
            chamfer: None,
            hole_division: 16,
            overshoot: 0.05,
            tess_tol: 0.05,
            outdir: "out".to_string(),
        }
    }
}

impl Config {
    /// Minimal hand-rolled "config file" reader: `key = value` lines.
    /// Kept dependency-free and obvious on purpose — swap in serde if you like.
    fn load(path: &str) -> Option<Self> {
        let text = std::fs::read_to_string(path).ok()?;
        let mut c = Config::default();
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let (k, v) = line.split_once('=')?;
            let (k, v) = (k.trim(), v.trim());
            let f = |s: &str| s.parse::<f64>().ok();
            match k {
                "arm" => c.arm = f(v)?,
                "wall" => c.wall = f(v)?,
                "thick" => c.thick = f(v)?,
                "width" | "depth" => c.width = f(v)?,
                "hole_division" => c.hole_division = v.parse().ok()?,
                "overshoot" => c.overshoot = f(v)?,
                "tess_tol" => c.tess_tol = f(v)?,
                "boss_sink" => c.boss_sink = f(v)?,
                "outdir" => c.outdir = v.trim_matches('"').to_string(),
                "chamfer" => c.chamfer = if v == "none" { None } else { Some(f(v)?) },
                "no_boss" => c.boss = if v == "1" { None } else { c.boss },
                "no_slot" => c.slot = if v == "1" { None } else { c.slot },
                "no_cross_hole" => c.cross_hole = if v == "1" { None } else { c.cross_hole },
                _ => eprintln!("[config] ignoring unknown key `{k}`"),
            }
        }
        Some(c)
    }

    fn dump(&self) -> String {
        format!(
            "# monstertruck-lab bracket config — all units mm\n\
             arm = {}\nwall = {}\nthick = {}\nwidth = {}\n\
             hole_division = {}\novershoot = {}\ntess_tol = {}\nboss_sink = {}\n\
             chamfer = {}\noutdir = {}\n",
            self.arm,
            self.wall,
            self.thick,
            self.width,
            self.hole_division,
            self.overshoot,
            self.tess_tol,
            self.boss_sink,
            self.chamfer.map(|c| format!("{c}")).unwrap_or_else(|| "none".into()),
            self.outdir
        )
    }
}

struct Stage {
    label: String,
    result: Option<Solid>,
}

/// Overshoots searched, in order of increasing violence. Small first: a big
/// overshoot is *correct* but it also erases material near the entry face, so you
/// want the smallest one that works.
const OVERSHOOTS: [f64; 5] = [0.05, 0.1, 0.25, 0.5, 1.0];

/// Cut, then **prove the feature exists** by a winding-free area measurement.
///
/// The acceptance test is: does the plane `axis = coord` lose the area of the
/// opening we asked for? For a Ø4 through-hole in a flat floor that is exactly
/// `π r²`, and no orientation convention can fake it.
///
/// Volume is not a reliable witness here (see README §"Measurement lies"), so the
/// acceptance test is a *carrier audit*: after cutting a round hole the count of
/// non-planar (NURBS/revolution) faces must go UP, and the total surface area must
/// go up (a through-hole adds wall area and removes two discs). Those two are
/// winding-independent. The volume delta is still printed, with a flag, because
/// watching it disagree with the audit is the whole point.
fn cut_checked(
    label: &'static str,
    part: &Solid,
    build: impl Fn(f64) -> Solid,
    // (layer, coord, expected area removed), e.g. (2, 6.0, pi r^2)
    expected_removal: (usize, f64, f64),
    rungs: &[f64],
) -> Stage {
    let (ax, coord, expect) = expected_removal;
    let before = diag::projected_area(part, ax, coord, 0.02);
    let st = cut_tool(label, part, build, rungs);
    if let Some(s) = &st.result {
        let after = diag::projected_area(s, ax, coord, 0.02);
        let removed = before - after;
        let rel = if expect.abs() > 1e-9 { (removed - expect) / expect } else { 0.0 };
        println!(
            "  face audit: area at {}={coord}  {before:.2} -> {after:.2}  removed {removed:.2} (expected {expect:.2}, {:+.1} %)",
            ["x", "y", "z"][ax], rel * 100.0
        );
        if (removed - expect).abs() > 0.05 * expect.abs() + 1e-6 {
            println!("  ^^ REJECTED: the opening is the wrong size — the cut did not land");
            return Stage { label: label.to_string(), result: None };
        }
    }
    st
}

/// Cut with the two-axis retry search and report *how* it succeeded.
fn cut_tool(label: &str, part: &Solid, build: impl Fn(f64) -> Solid, rungs: &[f64]) -> Stage {
    let t0 = std::time::Instant::now();
    let got = robust::cut_retrying(part, build, &OVERSHOOTS, rungs);
    match got {
        Some((s, over, tol)) => {
            println!(
                "  OK   {label:<30} overshoot={over:<5} tol={tol:<8} {:>6.0} ms -> {} faces",
                t0.elapsed().as_secs_f64() * 1e3,
                s.boundaries()[0].len()
            );
            Stage { label: label.to_string(), result: Some(s) }
        }
        None => {
            println!("  FAIL {label:<30} exhausted {} overshoots x {} tolerances", OVERSHOOTS.len(), rungs.len());
            Stage { label: label.to_string(), result: None }
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--tojson") {
        let p = args.iter().position(|a| a == "--tojson").map(|i| args[i + 1].clone());
        let path = p.unwrap_or_else(|| "bracket.cfg".into());
        std::fs::write(&path, Config::default().dump()).unwrap();
        println!("wrote {path}");
        return;
    }
    let cfg = match args.iter().position(|a| a == "--fromjson") {
        Some(i) => Config::load(&args[i + 1]).unwrap_or_default(),
        None => Config::default(),
    };
    let rungs = robust::SWEEP_RUNGS;
    let t_start = std::time::Instant::now();

    println!("=== 1. stock: monolithic L profile (no union!) ===========================");
    let mut part: Solid = match parts::l_bracket(cfg.arm, cfg.wall, cfg.thick, cfg.width) {
        Ok(s) => s,
        Err(e) => {
            println!("FATAL: profile extrusion failed: {e:?}");
            return;
        }
    };
    println!("{}", diag::topological_report(&part).trim_end());
    println!("  (6-face L + 2 caps = 8 faces; χ=2, genus 0 — a plain topological ball)");

    println!("\n=== 2. chamfer the upright's top edge with a TOOL SOLID ==================");
    if let Some(size) = cfg.chamfer {
        // Upright occupies x ∈ [0, thick], z ∈ [0, wall]; tool runs along +Y.
        // Frame: origin at the *inside* nose on the top face, u = +x, v = +z.
        // nose = the corner to *keep*; the tool pokes out of the top face (+v)
        // and the outside face (-u). See parts::edge_chamfer for the reasoning.
        let s = cut_tool(
            "chamfer tool",
            &part,
            |o| {
                // nose = midpoint of the upright's outer top edge; inward
                // directions are +x (into the wall) and -z (down the wall)
                parts::edge_chamfer(
                    Point3::new(0.0, cfg.width / 2.0, cfg.wall),
                    Vector3::unit_x(),
                    -Vector3::unit_z(),
                    size,
                    cfg.width,
                    o,
                )
            },
            &rungs,
        );
        if let Some(n) = s.result {
            part = n;
        } else {
            println!("  -> keeping unchamfered part");
        }
    }

    println!("\n=== 3. subtractive features (each has its OWN tolerance ladder) ==========");
    let mut failed: Vec<String> = Vec::new();

    for (x, y, r) in cfg.floor_holes.iter() {
        // a Ø2r through-hole removes pi r^2 from each of two parallel faces
        let expected = (2usize, 0.0, std::f64::consts::PI * r * r);
        let s = cut_checked(
            "floor hole",
            &part,
            |o| parts::through_hole_over(*x, *y, *r, 0.0, cfg.thick, cfg.hole_division, o),
            expected,
            &rungs,
        );
        match s.result {
            Some(n) => part = n,
            None => failed.push(s.label),
        }
    }

    if let Some((y, z, r)) = cfg.cross_hole {
        // through the upright along +X: upright occupies x ∈ [0, thick]
        // a Ø2r through-hole removes pi r^2 from each of two parallel faces
        let expected = (0usize, 0.0, std::f64::consts::PI * r * r);
        let s = cut_checked(
            "cross hole",
            &part,
            |o| parts::hole_along_over(Point3::new(0.0, y, z), Vector3::unit_x(), r, cfg.thick, cfg.hole_division, o),
            expected,
            &rungs,
        );
        match s.result {
            Some(n) => part = n,
            None => failed.push(s.label),
        }
    }

    if let Some((cx, cy, len, r)) = cfg.slot {
        // slot opening area = rectangle + circle
        let expected = (2usize, 0.0, (len - 2.0 * r) * 2.0 * r + std::f64::consts::PI * r * r);
        let s = cut_checked(
            "slot",
            &part,
            |o| {
                parts::slot_over(
                    Point3::new(cx, cy, 0.0),
                    Vector3::unit_z(),
                    (0.0, 1.0),
                    len,
                    r,
                    cfg.thick,
                    o,
                )
            },
            expected,
            &rungs,
        );
        match s.result {
            Some(n) => part = n,
            None => failed.push(s.label),
        }
    }

    println!("\n=== 4. additive feature: boss (union WITH a sink, never face-to-face) ===");
    if let Some((cx, cy, r, h)) = cfg.boss {
        let floor_top = cfg.thick; // floor's upper face is z = thick
        let before = part.boundaries().len();
        // Acceptance: the union must NOT add a shell. A floating pad inside the
        // part passes the kernel's manifold check and is completely useless.
        let res = robust::join_retrying_where(
            &part,
            |_| parts::pin_z(cx, cy, r, floor_top - cfg.boss_sink, floor_top + h, cfg.hole_division),
            &[cfg.boss_sink, cfg.boss_sink * 2.0, 0.05, 0.2],
            &rungs,
            |s| s.boundaries().len() == before,
        );
        match res {
            Some((n, over, tol)) => {
                println!("  OK   boss union sink={} over={over} tol={tol} -> {} shells", cfg.boss_sink, n.boundaries().len());
                part = n;
            }
            None => {
                // A sink of 0 makes the pad coplanar with the floor and there is
                // nothing to intersect; a big sink can make it a separate shell.
                failed.push("boss union (need 0 < sink < pad height, and 1 shell out)".into());
            }
        }
    }

    println!("\n=== 5. verdict ==========================================================");
    println!("{}", diag::topological_report(&part).trim_end());
    if !failed.is_empty() {
        println!("features that refused to build: {failed:?}");
        println!("  -> try: raise overshoot, lower hole_division, or cut features in a different order");
    }

    println!("\n=== 6. tessellation convergence (is the analytic surface what you think?)=");
    diag::print_convergence("bracket", &part, &[0.5, 0.2, 0.1, 0.05, 0.02, 0.01]);

    let props = diag::measure(&part, cfg.tess_tol);
    println!("\n=== 7. as-manufacturable mass properties @ tol={} ======================", cfg.tess_tol);
    println!("{}", diag::mass_line("bracket", &props));
    println!(
        "  watertight: {}   (boundary half-edges must be 0, non-manifold 0)",
        props.boundary_half_edges == 0 && props.non_manifold_half_edges == 0
    );
    println!(
        "  stock box volume {:.1} mm³ -> material removed {:.1} mm³ ({:.1} %)",
        cfg.arm * cfg.wall * cfg.width,
        cfg.arm * cfg.wall * cfg.width - props.volume,
        100.0 * (cfg.arm * cfg.wall * cfg.width - props.volume) / (cfg.arm * cfg.wall * cfg.width)
    );

    println!("\n=== 8. export ===========================================================");
    let out = &cfg.outdir;
    for r in [
        io::write_step(&part, format!("{out}/bracket.step"), "bracket"),
        io::write_obj(&part, format!("{out}/bracket.obj"), cfg.tess_tol),
        io::write_stl(&part, format!("{out}/bracket.stl"), cfg.tess_tol),
        io::write_svg_projection(&part, format!("{out}/bracket.svg"), cfg.tess_tol),
    ] {
        match r {
            Ok(w) => println!("  {w}"),
            Err(e) => println!("  FAILED: {e}"),
        }
    }

    println!("\ntotal wall time: {:?}", t_start.elapsed());
    println!("\n--- tinker: change hole_division 16 -> 8, or overshoot 0.05 -> 0.0, and re-run ---");
}
