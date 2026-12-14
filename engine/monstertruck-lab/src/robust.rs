//! # Robustness: how to call a CSG kernel without lying to yourself
//!
//! The boolean engine in monstertruck 0.4.x is an SSI (surface–surface
//! intersection) marcher. Its `tol` argument is **the distance below which two
//! points are considered the same point**. That single number decides whether
//! your result is a watertight solid or a `NotClosedShell` error.
//!
//! Measured on this machine (0.4.3, x86_64), all reproducible:
//!
//! | operation                              | tol window that works |
//! |----------------------------------------|----------------------|
//! | cube − piercing cylinder (r=0.28)      | 0.01 … ∞ (fails at 1e-3) |
//! | cube − cylinder r=2 in 40 mm cube      | 1e-4 works (fine features) |
//! | cube ∪ cube on an exact shared face    | **never** — any tol |
//! | cube ∪ cube, second inflated by 0.3    | 0.05 works |
//! | blind hole with coplanar bottom        | **never** |
//! | through-hole, tool overshooting 1 mm   | 0.01 works |
//!
//! The lessons, in priority order:
//!
//! 1. **Overshoot tools.** Every subtractive tool should stick out of the part
//!    by ~1–2 % of the part's smallest feature. A tool face exactly coplanar
//!    with a target face leaves a zero-area intersection curve, which the
//!    marcher cannot classify.
//! 2. **Never union face-to-face.** Overlap volumes, don't abut them. If you
//!    *must* abut, inflate the smaller operand in the two axes you don't care
//!    about.
//! 3. **Use a ladder, not a guess.** [`ladder`] tries a logarithmic sweep and
//!    reports which tol survived. Cost is one boolean per rung, so keep the
//!    ladder short in hot loops.
//! 4. **Gate every result.** [`gate`] re-validates the returned solid
//!    (closed, oriented, consistent). A boolean that "succeeds" can still hand
//!    back a shell with reversed faces.
//! 5. **Contain the panics.** `fillet_edges` can index out of bounds on
//!    multi-edge chains. [`contain`] turns that into `None` instead of a dead
//!    process.

use crate::kernel::*;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Which boolean, for reporting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    /// Intersection / subtraction-of-inverse (the kernel's `and`).
    And,
    /// Union (the kernel's `or`).
    Or,
}

/// Outcome of one attempt.
#[derive(Clone, Debug)]
pub struct Attempt {
    pub tol: f64,
    pub ok: bool,
    pub faces: usize,
    pub ms: f64,
    pub err: Option<String>,
}

/// Try `op(a, b, tol)` once, timing it and validating the result.
pub fn attempt(op: Op, a: &Solid, b: &Solid, tol: f64) -> (Option<Solid>, Attempt) {
    let t0 = std::time::Instant::now();
    let r = match op {
        Op::And => monstertruck::solid::and(a, b, tol),
        Op::Or => monstertruck::solid::or(a, b, tol),
    };
    let ms = t0.elapsed().as_secs_f64() * 1e3;
    match r {
        Ok(s) => {
            let faces = s.boundaries().first().map(|sh| sh.len()).unwrap_or(0);
            let valid = gate_topology(&s).is_ok();
            let att = Attempt {
                tol,
                ok: valid,
                faces,
                ms,
                err: if valid { None } else { Some("returned but failed validation".into()) },
            };
            if valid { (Some(s), att) } else { (None, att) }
        }
        Err(e) => (
            None,
            Attempt { tol, ok: false, faces: 0, ms, err: Some(format!("{e}")) },
        ),
    }
}

/// A logarithmic tolerance sweep. Returns the first survivor **and** the full
/// trace, because the trace is the interesting part: it tells you how wide your
/// stable window is. A one-rung-wide window means your model is fragile and the
/// next feature will break it.
pub fn ladder(op: Op, a: &Solid, b: &Solid, rungs: &[f64]) -> (Option<(Solid, f64)>, Vec<Attempt>) {
    let mut trace = Vec::with_capacity(rungs.len());
    for &tol in rungs {
        let (got, att) = attempt(op, a, b, tol);
        trace.push(att);
        if let Some(s) = got {
            return (Some((s, tol)), trace);
        }
    }
    (None, trace)
}

/// **The practical recipe, in one function.** A boolean is not a function of
/// `tol` alone: it is a function of `(overshoot, tol)`, and the safe region moves
/// with the geometry. So search *both* axes, rebuilding the tool each time.
///
/// `build_tool` receives an overshoot and returns the (already inverted) tool.
/// The search order is: small overshoot × fine tolerance first (best geometry),
/// then progressively more aggressive, because a large overshoot eats material
/// you wanted and a large tolerance rounds features you wanted sharp.
///
/// Returns `(solid, overshoot, tol)` so you can log *how* it was obtained. A part
/// that only builds at `(0.5, 5e-3)` is a part whose dimensions are too tight for
/// the kernel — treat that as a design smell, not a victory.
pub fn cut_retrying<F>(
    part: &Solid,
    build_tool: F,
    overshoots: &[f64],
    rungs: &[f64],
) -> Option<(Solid, f64, f64)>
where
    F: Fn(f64) -> Solid,
{
    cut_retrying_where(part, build_tool, overshoots, rungs, |_| true)
}

/// As [`cut_retrying`] but with an **acceptance predicate**.
///
/// This is the escape hatch you will need constantly. `Ok(solid)` from the kernel
/// means "the result passed the kernel's own manifold check", not "the result is
/// what you asked for". Measured failure modes that pass the kernel's check:
///
/// * the pad you unioned in comes back as a *second* shell, floating inside the
///   part (`boundaries().len() == 2`);
/// * the cut removes nothing, leaving the original face count;
/// * the cut removes a through-hole's worth of material but leaves a
///   point-coincident (singular) vertex behind.
///
/// So: state your acceptance criteria as code, and let the search find an
/// (overshoot, tol) pair that satisfies them.
pub fn cut_retrying_where<F, A>(
    part: &Solid,
    build_tool: F,
    overshoots: &[f64],
    rungs: &[f64],
    accept: A,
) -> Option<(Solid, f64, f64)>
where
    F: Fn(f64) -> Solid,
    A: Fn(&Solid) -> bool,
{
    for &over in overshoots {
        let tool = build_tool(over);
        for &tol in rungs {
            // a panic inside the kernel is a legitimate failure mode here
            let got = contain("boolean", || attempt(Op::And, part, &tool, tol));
            if let Some((Some(s), _)) = got {
                if accept(&s) {
                    return Some((s, over, tol));
                }
            }
        }
    }
    None
}

/// As [`cut_retrying`] but for unions.
pub fn join_retrying<F>(
    part: &Solid,
    build_tool: F,
    overshoots: &[f64],
    rungs: &[f64],
) -> Option<(Solid, f64, f64)>
where
    F: Fn(f64) -> Solid,
{
    join_retrying_where(part, build_tool, overshoots, rungs, |_| true)
}

/// As [`cut_retrying_where`] but for unions. For a union of a pad into a part you
/// almost always want `accept = |s| s.boundaries().len() == part.boundaries().len()`,
/// because a floating extra shell is the classic silent failure.
pub fn join_retrying_where<F, A>(
    part: &Solid,
    build_tool: F,
    overshoots: &[f64],
    rungs: &[f64],
    accept: A,
) -> Option<(Solid, f64, f64)>
where
    F: Fn(f64) -> Solid,
    A: Fn(&Solid) -> bool,
{
    for &over in overshoots {
        let tool = build_tool(over);
        for &tol in rungs {
            let got = contain("boolean", || attempt(Op::Or, part, &tool, tol));
            if let Some((Some(s), _)) = got {
                if accept(&s) {
                    return Some((s, over, tol));
                }
            }
        }
    }
    None
}

/// Convenience: `and` (subtract-an-inverse / intersect) over the default ladder.
pub fn cut(a: &Solid, tool: &Solid) -> Option<Solid> {
    ladder(Op::And, a, tool, &DEFAULT_RUNGS).0.map(|(s, _)| s)
}

/// Convenience: `or` over the default ladder.
pub fn join(a: &Solid, b: &Solid) -> Option<Solid> {
    ladder(Op::Or, a, b, &DEFAULT_RUNGS).0.map(|(s, _)| s)
}

/// Tolerance rungs for mm-scale parts — **measured**, not guessed.
///
/// See `examples/stability_map.rs` for the map this came from. For a 6 mm plate
/// with Ø4 holes the survivable band is `tol ∈ [1e-4, 2e-3]` with a tool
/// overshoot of 0.01–0.05 mm. Above ~5e-3 the SSI marcher starts to fuse
/// points that should stay distinct and either errors or returns an empty solid.
///
/// **Treat these as a starting point to re-measure, not as a constant.**
/// The window scales with feature size: a 500 mm part needs a wider band.
pub const DEFAULT_RUNGS: [f64; 6] = [1e-4, 2e-4, 5e-4, 1e-3, 2e-3, 5e-3];

/// A wider ladder used by the retry search: three decades, coarse in the middle
/// where the measured success plateaus are. Eleven booleans worst case — cheap
/// compared to a human debugging a `NotClosedShell`.
pub const SWEEP_RUNGS: [f64; 7] = [1e-4, 2e-4, 5e-4, 1e-3, 2e-3, 5e-3, 1e-2];

/// Two independent verdicts. **Keep them separate — conflating them is the
/// most common way to convince yourself a working part is broken.**
///
/// * [`gate_topology`] — is this a well-formed solid? Cheap. Run it on
///   everything, including boolean output.
/// * [`gate_geometry`] — do the analytic carriers agree with the topology to
///   within `TOLERANCE`? Expensive, and **expected to fail on boolean output**.
///
/// Measured (0.4.3): a plate cut by a cylinder returns `Closed`, connected,
/// 42 faces — with `is_geometric_consistent() == false`. The reason is sound:
/// the cut introduces `IntersectionCurve`s which are solved numerically, so the
/// edge↔curve round-trip is only accurate to the boolean `tol`, not to
/// `TOLERANCE` (1e-6). Gating on geometry-consistency after a boolean rejects
/// every good result you will ever produce.
///
/// **What to do instead:** validate boolean output *empirically* — tessellate it
/// and check that the triangle soup is watertight and the volume is sane
/// ([`crate::diag::measure`]). Geometry you *authored* (profiles, extrusions,
/// imported STEP) should pass [`gate_geometry`].
pub fn gate_topology(solid: &Solid) -> std::result::Result<(), String> {
    let shells = solid.boundaries();
    if shells.is_empty() {
        return Err("no boundary shells (kernel returned an EMPTY solid)".into());
    }
    for (i, sh) in shells.iter().enumerate() {
        if sh.is_empty() {
            return Err(format!("shell {i} is empty"));
        }
        match sh.shell_condition() {
            monstertruck::topology::shell::ShellCondition::Oriented
            | monstertruck::topology::shell::ShellCondition::Closed => {}
            other => return Err(format!("shell {i} condition = {other:?}")),
        }
        if !sh.is_connected() {
            return Err(format!("shell {i} is not connected"));
        }
    }
    Ok(())
}

/// See [`gate_topology`]. Only meaningful for geometry you authored.
pub fn gate_geometry(solid: &Solid) -> std::result::Result<(), String> {
    for (i, sh) in solid.boundaries().iter().enumerate() {
        if !sh.is_geometric_consistent() {
            return Err(format!(
                "shell {i}: analytic carriers disagree with topology (expected after a boolean)"
            ));
        }
    }
    Ok(())
}

/// Full report, no early exit — tells you *everything* that is wrong.
pub fn diagnose(solid: &Solid) -> String {
    let mut out = String::new();
    let shells = solid.boundaries();
    out.push_str(&format!("shells: {}\n", shells.len()));
    for (i, sh) in shells.iter().enumerate() {
        out.push_str(&format!(
            "  [{i}] faces={:<4} condition={:?} connected={} geo_consistent={}\n",
            sh.len(),
            sh.shell_condition(),
            sh.is_connected(),
            sh.is_geometric_consistent()
        ));
    }
    out.push_str(&format!("  topology gate: {:?}\n", gate_topology(solid)));
    out.push_str(&format!("  geometry gate: {:?}\n", gate_geometry(solid)));
    out
}

/// Run a fallible, potentially panicking kernel call and turn panics into
/// `None`. The fillet engine indexes raw arrays while walking face adjacency;
/// on a 12-edge cube chain it goes out of bounds rather than returning an error.
pub fn contain<T>(label: &str, f: impl FnOnce() -> T) -> Option<T> {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(v) => Some(v),
        Err(_) => {
            eprintln!("[contained panic] {label}");
            None
        }
    }
}

/// Print a ladder trace as a one-line stability fingerprint.
///
/// ```text
/// and ✓ ✓ · ✓ · ·    tol 5.0e-3 1.0e-2 2.0e-2 5.0e-2 1.0e-1 1.0e-3
/// ```
pub fn fingerprint(label: &str, trace: &[Attempt]) {
    let marks: String = trace
        .iter()
        .map(|a| if a.ok { "✓" } else { "·" })
        .collect::<Vec<_>>()
        .join(" ");
    let tols: String = trace.iter().map(|a| format!("{:.0e}", a.tol)).collect::<Vec<_>>().join(" ");
    let hits = trace.iter().filter(|a| a.ok).count();
    println!("  {label:<34} {marks}   [{tols}]  {hits}/{}", trace.len());
}

/// Find the widest *contiguous* run of successful rungs: your actual safety
/// margin. One rung is luck; three rungs is engineering.
pub fn widest_run(trace: &[Attempt]) -> usize {
    let mut best = 0;
    let mut cur = 0;
    for a in trace {
        if a.ok {
            cur += 1;
            best = best.max(cur);
        } else {
            cur = 0;
        }
    }
    best
}

/// A fine sweep for when you need to know the *exact* failure boundary.
/// Costs `n` booleans — use it on a failing case, not in a loop.
pub fn boundary_sweep(op: Op, a: &Solid, b: &Solid, lo: f64, hi: f64, n: usize) -> Vec<Attempt> {
    (0..n)
        .map(|i| {
            let t = lo * (hi / lo).powf(i as f64 / (n.max(2) - 1) as f64);
            attempt(op, a, b, t).1
        })
        .collect()
}
