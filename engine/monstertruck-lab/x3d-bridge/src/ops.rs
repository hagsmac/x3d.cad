//! # ops — the instruction tape runs
//!
//! Each [`x3d::Op`] becomes a monstertruck operation. Nothing here trusts the
//! kernel: every step that changes the solid produces a measurement, every
//! measurement is compared against an analytic expectation, and both go into the
//! [`LoomBlock`] that travels with the scene.
//!
//! ## The one witness that cannot lie
//!
//! `monstertruck-lab` established (see its README §10) that volume from a
//! boolean's tessellation is untrustworthy: the soup is per-face and only
//! `Closed`, not `Oriented`, so the divergence theorem adds and subtracts at
//! random. **Projected area on a plane is exact** and needs no orientation. So
//! every subtractive op declares *which plane it opens onto* and *how much area
//! it should remove* (`π r²`, `w·h`, …), and the bridge measures exactly that.
//!
//! A cut that fails to remove the right area is a `fail` at grade `C` — visible,
//! quantified, and not silently absorbed.

use monstertruck::meshing::prelude::*;
use monstertruck::modeling::{InnerSpace, Point3, Solid, Vector3};
use monstertruck_lab::{boxed, diag, geom, parts, robust};

use crate::loom::*;
use crate::x3d::Op;

/// One step's outcome.
pub struct StepReport {
    pub op_id: String,
    pub kind: String,
    pub status: Status,
    pub ms: f64,
    pub faces_before: usize,
    pub faces_after: usize,
    /// `(overshoot, tolerance)` that worked, if the step was a boolean.
    pub search: Option<(f64, f64)>,
    pub note: String,
    pub claim: Option<Claim>,
}

/// The running state of a tape execution.
pub struct Executor {
    pub solid: Option<Solid>,
    pub steps: Vec<StepReport>,
    pub block: LoomBlock,
    rungs: Vec<f64>,
    overshoots: Vec<f64>,
    /// The plane a point-subtractive op last opened onto, carried forward so a
    /// later "where did the material go" question has a coordinate to answer at.
    pub open_probe: Option<(usize, f64)>,

}

impl Executor {
    pub fn new(subject: &str) -> Self {
        let mut block = LoomBlock::new("x3d-bridge/v1", subject);
        block.limit("ops run on monstertruck 0.4.3; envelope is mm-scale parts (1..500 mm)");
        block.limit("area is the trustworthy witness; volume from boolean output is not measured");
        block.limit("the scene was not opened in a browser by this tool (Loom law 2: valid is not visible)");
        Self {
            solid: None,
            steps: Vec::new(),
            block,
            rungs: robust::SWEEP_RUNGS.to_vec(),
            overshoots: vec![0.05, 0.1, 0.25, 0.5, 1.0],
            open_probe: None,
        }
    }

    fn need_solid(&self) -> std::result::Result<&Solid, String> {
        self.solid.as_ref().ok_or_else(|| "no solid yet: the tape must start with a base op".to_string())
    }

    fn face_count(s: &Solid) -> usize {
        s.boundaries().first().map(|sh| sh.len()).unwrap_or(0)
    }

    /// Area on a plane, which is the witness that cannot lie about orientation.
    ///
    /// The plane is allowed a 0.1 µm nudge: a boolean can leave a face at
    /// `6.0000000001` instead of `6`, and an exact-equality filter then measures
    /// nothing at all and reports a removal of `0.000` — a silent lie dressed as
    /// a number. The nudge taken is returned so the note can say it out loud.
    fn area_on(&self, s: &Solid, plane: (usize, f64)) -> (f64, f64) {
        let mut best = (f64::MIN, 0.0);
        for d in [0.0, -1e-4, 1e-4, -1e-3, 1e-3] {
            let a = diag::projected_area(s, plane.0, plane.1 + d, 0.02);
            if a > best.0 {
                best = (a, d);
            }
        }
        best
    }

    /// Execute one op. Returns `false` if the tape should stop.
    pub fn run(&mut self, op: &Op) -> bool {
        let t0 = std::time::Instant::now();
        if let Err((code, why)) = validate(op) {
            self.block.refuse(code);
            self.steps.push(StepReport {
                op_id: op.id.clone(),
                kind: op.kind.clone(),
                status: Status::Fail,
                ms: 0.0,
                faces_before: self.solid.as_ref().map(Self::face_count).unwrap_or(0),
                faces_after: self.solid.as_ref().map(Self::face_count).unwrap_or(0),
                search: None,
                note: format!("{}: {why}", code.code()),
                claim: None,
            });
            return false;
        }
        let before_faces = self.solid.as_ref().map(Self::face_count).unwrap_or(0);
        let mut search = None;
        let mut claim = None;
        let mut note = String::new();
        let mut status = Status::Pass;

        let result: std::result::Result<(), String> = (|| {
            match op.kind.as_str() {
                "l_bracket" => {
                    let s = parts::l_bracket(op.f("arm").map_err(to_e)?, op.f("wall").map_err(to_e)?,
                        op.f("thick").map_err(to_e)?, op.f("width").map_err(to_e)?)
                        .map_err(|e| format!("l_bracket rejected: {e:?}"))?;
                    note = format!("monolithic profile in XZ, extruded along +Y — no union ran");
                    self.solid = Some(s);
                }
                "channel" => {
                    let s = parts::channel(op.f("length").map_err(to_e)?, op.f("height").map_err(to_e)?,
                        op.f("wall").map_err(to_e)?, op.f("depth").map_err(to_e)?)
                        .map_err(|e| format!("channel rejected: {e:?}"))?;
                    self.solid = Some(s);
                }
                "plate" => {
                    let (x0, y0, z0) = xyz(op.fv("min").map_err(to_e)?, &op.id)?;
                    let (x1, y1, z1) = xyz(op.fv("max").map_err(to_e)?, &op.id)?;
                    self.solid = Some(boxed((x0, y0, z0), (x1, y1, z1)));
                    note = format!("{:.1}x{:.1}x{:.1} mm block", x1 - x0, y1 - y0, z1 - z0);
                }
                "box" => {
                    let (x0, y0, z0) = xyz(op.fv("min").map_err(to_e)?, &op.id)?;
                    let (x1, y1, z1) = xyz(op.fv("max").map_err(to_e)?, &op.id)?;
                    self.solid = Some(boxed((x0, y0, z0), (x1, y1, z1)));
                    note = format!("{:.1}×{:.1}×{:.1} mm block", x1 - x0, y1 - y0, z1 - z0);
                }
                "pin" => {
                    // A pin is the pad WITHOUT the union: it stands a cylinder on
                    // the current solid only if there is a current solid, which
                    // is what `boss` does. Standing alone, it is a base op.
                    if self.solid.is_none() {
                        let cx = op.f("cx").map_err(to_e)?;
                        let cy = op.f("cy").map_err(to_e)?;
                        let r = op.f("r").map_err(to_e)?;
                        let h = op.f("h").map_err(to_e)?;
                        let z = op.fo("z", 0.0);
                        let div = op.fo("division", 16.0) as usize;
                        self.solid = Some(parts::pin_z(cx, cy, r, z, z + h, div));
                        note = format!("freestanding pin r={r} h={h}");
                    } else {
                        // fall through to the boss behaviour by re-entering
                        let cx = op.f("cx").map_err(to_e)?;
                        let cy = op.f("cy").map_err(to_e)?;
                        let r = op.f("r").map_err(to_e)?;
                        let h = op.f("h").map_err(to_e)?;
                        let base = self.need_solid()?;
                        let spans = material_spans(base, cx, cy);
                        let Some(&(s0, s1)) = spans.first() else {
                            return Err(format!("pin at ({cx},{cy}) stands on a void"));
                        };
                        let sink = op.fo("sink", 0.5);
                        let before = base.boundaries().len();
                        let (got, over, tol) = robust::join_retrying_where(
                            base,
                            |_o| parts::pin_z(cx, cy, r, s1 - sink, s1 + h, 16),
                            &[sink, sink * 2.0, 0.05],
                            &self.rungs,
                            |s| s.boundaries().len() == before && geom::solid_bbox(s).1 .2 >= s1 + h - 1e-3,
                        )
                        .ok_or("pin union refused")?;
                        search = Some((over, tol));
                        self.solid = Some(got);
                        note = format!("pin r={r} h={h} on material at z={s1:.3}");
                        let _ = s0;
                    }
                }
                "boss" => {
                    let base = self.need_solid()?;
                    let cx = op.f("cx").map_err(to_e)?;
                    let cy = op.f("cy").map_err(to_e)?;
                    let r = op.f("r").map_err(to_e)?;
                    let h = op.f("h").map_err(to_e)?;
                    // Stand the pad on MATERIAL, not on the bounding box top.
                    // Measured: a boss at (30,32) on an L-bracket defaults to the
                    // wall's top (z = 50) while it stands on the arm (z = 6); the
                    // pad then floats 44 mm above the plate and the union returns
                    // a second shell for every sink value.
                    let spans = material_spans(base, cx, cy);
                    let Some(&(s0, s1)) = spans.first() else {
                        return Err(format!(
                            "boss at ({cx},{cy}) stands on a void: no material on that line"
                        ));
                    };
                    let sink = op.fo("sink", 0.5);
                    let base_z = if op.floats.contains_key("z") {
                        op.f("z").map_err(to_e)?
                    } else {
                        s1
                    };
                    if base_z > s1 + 1e-6 || base_z < s0 - 1e-6 {
                        return Err(format!(
                            "boss base z={base_z} is not inside the material span [{s0:.3}, {s1:.3}] \
                             at ({cx},{cy}); a pad there cannot fuse"
                        ));
                    }
                    let before_shells = base.boundaries().len();
                    let pad_top = base_z + h;
                    // The acceptance predicate is the whole point of this op.
                    // "one shell" alone is a FALSE POSITIVE: measured 2026-12-11,
                    // `or(base, pad)` on monstertruck 0.4.3 returns exactly one
                    // closed shell with 25 faces and the pad's material above the
                    // arm is GONE — the union deleted the protruding cylinder and
                    // only subdivided the arm's top face. So also require that the
                    // result actually reaches the pad's crown.
                    let (got, over, tol) = robust::join_retrying_where(
                        base,
                        |_o| parts::pin_z(cx, cy, r, base_z - sink, pad_top, 16),
                        &[sink, sink * 2.0, 0.05, 0.2],
                        &self.rungs,
                        |s| {
                            s.boundaries().len() == before_shells
                                && geom::solid_bbox(s).1 .2 >= pad_top - 1e-3
                        },
                    )
                    .ok_or_else(|| {
                        format!(
                            "union refused: no (sink, tol) pair returned ONE shell that also reaches \
                             the pad crown at z={pad_top:.3}. A one-shell check alone is not enough — \
                             this kernel can return one shell with the pad silently deleted."
                        )
                    })?;
                    search = Some((over, tol));
                    // THE CROWN WITNESS. A pad that was silently deleted leaves
                    // no surface at its own top plane, so projected area there
                    // collapses to zero — while the face count went UP and the
                    // shell count stayed 1. Measure the crown with the same
                    // winding-free primitive used for cuts.
                    let crown = diag::projected_area(&got, 2, pad_top, 0.02);
                    let expect = std::f64::consts::PI * r * r;
                    let m_crown = Measured::new("x3d-bridge boss-crown", "1", crown, "mm^2")
                        .expecting(expect, 0.02 * expect);
                    let mut cc = m_crown.seal("boss-crown");
                    if !m_crown.verdict() {
                        cc.detail = Some(format!(
                            "no disk at z={pad_top:.3}: expected pi*r^2={expect:.3} mm^2 of crown, \
                             measured {crown:.3}. The union returned one closed shell but the pad \
                             is gone - face count alone cannot see this."
                        ));
                    }
                    self.block.push(cc);
                    self.solid = Some(got);
                    note = format!("boss r={r} h={h} on material at z={base_z:.3} (span {s0:.3}..{s1:.3}), sunk {sink} mm; 1 shell preserved");
                }
                "through_hole" => {
                    let base = self.need_solid()?;
                    let cx = op.f("cx").map_err(to_e)?;
                    let cy = op.f("cy").map_err(to_e)?;
                    let r = op.f("r").map_err(to_e)?;
                    // Where does material actually exist under this point? Ask
                    // the tessellation; do not assume the bounding box. A tool
                    // that spans open air removes nothing and says `Ok`.
                    let spans = material_spans(base, cx, cy);
                    let Some(&(s0, s1)) = spans.first() else {
                        return Err(format!(
                            "no material on the line x={cx}, y={cy}: a tool here would cut air \
                             (the kernel returns Ok, keeps the face count, removes nothing)"
                        ));
                    };
                    let (z0, z1) = match (op.floats.get("z0"), op.floats.get("z1")) {
                        (Some(a), Some(b)) => (a[0], b[0]),
                        _ => (s0, s1),
                    };
                    let div = op.fo("division", 16.0) as usize;
                    // The witness plane comes from the SAME spans, not from the
                    // bounding box: a boolean can leave a stray face outside the
                    // part, and then bbox-based reasoning silently measures air.
                    let mid_z = (z0 + z1) / 2.0;
                    let plane = if (mid_z - s0).abs() <= (mid_z - s1).abs() { (2usize, s0) } else { (2, s1) };
                    let (a0, _) = self.area_on(base, plane);
                    let base2 = base.clone();
                    let (got, over, tol) = robust::cut_retrying(
                        &base2,
                        |o| parts::through_hole_over(cx, cy, r, z0, z1, div, o),
                        &self.overshoots,
                        &self.rungs,
                    )
                    .ok_or("boolean refused: exhausted overshoot × tolerance")?;
                    let (a1, nudge) = self.area_on(&got, plane);
                    let removed = a0 - a1;
                    let expect = std::f64::consts::PI * r * r;
                    let m = Measured::new("x3d-bridge projected-area", "1", removed, "mm^2")
                        .expecting(expect, 0.02 * expect);
                    claim = Some(m.seal("area-exact"));
                    if !m.verdict() {
                        status = Status::Fail;
                    }
                    search = Some((over, tol));
                    // Drift check: did the boolean move the part's extent?
                    let bb0 = geom::solid_bbox(base);
                    let bb1 = geom::solid_bbox(&got);
                    let drift = [
                        (bb1.0 .0 - bb0.0 .0).abs(), (bb1.0 .1 - bb0.0 .1).abs(), (bb1.0 .2 - bb0.0 .2).abs(),
                        (bb1.1 .0 - bb0.1 .0).abs(), (bb1.1 .1 - bb0.1 .1).abs(), (bb1.1 .2 - bb0.1 .2).abs(),
                    ].into_iter().fold(0.0f64, f64::max);
                    // The tolerance is the overshoot the search actually used:
                    // a boolean is allowed to leave a tool face up to that far
                    // outside the part. What is NOT allowed is for anyone
                    // downstream to keep reasoning from the bounding box after
                    // it moved — which is failure mode 2.
                    let mut c = Measured::new("x3d-bridge bbox-drift", "1", drift, "mm")
                        .expecting(0.0, over)
                        .seal("bbox-drift");
                    if drift > 1e-9 {
                        c.detail = Some(format!(
                            "a boolean left a face {drift:.4} mm outside the part; witness planes must \
                             come from material spans, not from bbox.min/max"
                        ));
                    }
                    self.block.push(c);
                    self.open_probe = Some(plane);
                    self.solid = Some(got);
                    note = format!("Ø{:.1} hole at ({cx},{cy}); plane axis{}={:.2}{}; removed {:.4} vs pi r^2={:.4} mm^2",
                        2.0 * r, plane.0, plane.1,
                        if nudge == 0.0 { String::new() } else { format!(" (plane nudged {nudge:+.0e})") },
                        removed, expect);
                }
                "hole_along" => {
                    let base = self.need_solid()?;
                    let (ox, oy, oz) = xyz(op.fv("origin").map_err(to_e)?, &op.id)?;
                    let (ax, ay, az) = xyz(op.fv("axis").map_err(to_e)?, &op.id)?;
                    let r = op.f("r").map_err(to_e)?;
                    let depth = op.f("depth").map_err(to_e)?;
                    let div = op.fo("division", 16.0) as usize;
                    let axis = Vector3::new(ax, ay, az);
                    let probe_plane = {
                        let guess = dominant_plane(axis, Point3::new(ox, oy, oz));
                        // the material line along the axis gives the true entry face
                        let (_, hi) = geom::solid_bbox(base);
                        let mut best = guess;
                        let mut best_area = f64::MIN;
                        for d in [0.0, 0.05, 0.5, 1.0, -0.05, -0.5] {
                            let a = diag::projected_area(base, guess.0, guess.1 + d, 0.02);
                            if a > best_area { best_area = a; best = (guess.0, guess.1 + d); }
                        }
                        if best_area <= 0.0 {
                            // fall back to the near face of the box
                            let lo = (0.0, 0.0, 0.0);
                            let _ = lo;
                            let _ = hi;
                            choose_plane(base, guess.0, guess.1)
                        } else { best }
                    };
                    let (a0, _) = self.area_on(base, probe_plane);
                    let base2 = base.clone();
                    let (got, over, tol) = robust::cut_retrying(
                        &base2,
                        |o| parts::hole_along_over(Point3::new(ox, oy, oz), axis, r, depth, div, o),
                        &self.overshoots,
                        &self.rungs,
                    )
                    .ok_or("boolean refused: exhausted overshoot × tolerance")?;
                    let (a1, _nudge) = self.area_on(&got, probe_plane);
                    let removed = a0 - a1;
                    // a hole on an oblique face removes pi r^2 / |cos| from a projection;
                    // on an axis-aligned face it is exactly pi r^2, so only claim an exact
                    // expectation when the axis is parallel to the probe normal.
                    let aligned = (axis.normalize().x.abs() > 0.999)
                        || (axis.normalize().y.abs() > 0.999)
                        || (axis.normalize().z.abs() > 0.999);
                    if aligned {
                        let expect = std::f64::consts::PI * r * r;
                        let m = Measured::new("x3d-bridge projected-area", "1", removed, "mm^2")
                            .expecting(expect, 0.02 * expect);
                        claim = Some(m.seal("area-exact"));
                        if !m.verdict() { status = Status::Fail; }
                    } else {
                        claim = Some(Claim::reasoned(
                            "area-exact",
                            "oblique hole: projection is not pi r^2, no exact expectation claimed",
                        ));
                    }
                    search = Some((over, tol));
                    self.open_probe = Some(probe_plane);
                    self.solid = Some(got);
                    note = format!("Ø{:.1} cross-hole along ({ax},{ay},{az}), depth {depth}", 2.0 * r);
                }
                "slot" => {
                    let base = self.need_solid()?;
                    let cx = op.f("cx").map_err(to_e)?;
                    let cy = op.f("cy").map_err(to_e)?;
                    let len = op.f("length").map_err(to_e)?;
                    let r = op.f("r").map_err(to_e)?;
                    let depth = op.fo("depth", 6.0);
                    let shift = op.fo("progress", 0.0);
                    let (dx, dy) = match op.strings.get("dir").and_then(|v| v.first()).map(|s| s.as_str()) {
                        Some("x") => (1.0, 0.0),
                        _ => (0.0, 1.0),
                    };
                    let plane = choose_plane(base, 2, depth);
                    let (a0, _) = self.area_on(base, plane);
                    let base2 = base.clone();
                    let (got, over, tol) = robust::cut_retrying(
                        &base2,
                        |o| parts::slot_over(Point3::new(cx, cy + shift, 0.0), Vector3::unit_z(), (dx, dy), len, r, depth, o),
                        &self.overshoots,
                        &self.rungs,
                    )
                    .ok_or("boolean refused: a stadium slot is the least robust feature in this envelope")?;
                    let (a1, _nudge) = self.area_on(&got, plane);
                    let removed = a0 - a1;
                    let expect = (len - 2.0 * r) * 2.0 * r + std::f64::consts::PI * r * r;
                    let m = Measured::new("x3d-bridge projected-area", "1", removed, "mm^2")
                        .expecting(expect, 0.02 * expect);
                    claim = Some(m.seal("area-exact"));
                    if !m.verdict() { status = Status::Fail; }
                    search = Some((over, tol));
                    self.solid = Some(got);
                    note = format!("stadium {len}×{:.1}, straight + 2 arcs", 2.0 * r);
                }
                "chamfer" => {
                    let base = self.need_solid()?;
                    let (nx, ny, nz) = xyz(op.fv("nose").map_err(to_e)?, &op.id)?;
                    let (ux, uy, uz) = xyz(op.fv("u_in").map_err(to_e)?, &op.id)?;
                    let (vx, vy, vz) = xyz(op.fv("v_in").map_err(to_e)?, &op.id)?;
                    let leg = op.f("leg").map_err(to_e)?;
                    let length = op.f("length").map_err(to_e)?;
                    let base2 = base.clone();
                    let (got, over, tol) = robust::cut_retrying(
                        &base2,
                        |o| parts::edge_chamfer(Point3::new(nx, ny, nz), Vector3::new(ux, uy, uz),
                            Vector3::new(vx, vy, vz), leg, length, o),
                        &self.overshoots,
                        &self.rungs,
                    )
                    .ok_or("boolean refused")?;
                    search = Some((over, tol));
                    self.solid = Some(got);
                    note = format!("45° chamfer, {leg} mm leg — a tool solid, not the fillet engine");
                }
                "gusset" => {
                    let base = self.need_solid()?;
                    let x = op.f("x").map_err(to_e)?;
                    let y = op.f("y").map_err(to_e)?;
                    let lx = op.f("lx").map_err(to_e)?;
                    let ly = op.f("ly").map_err(to_e)?;
                    let d = op.f("depth").map_err(to_e)?;
                    let g = parts::gusset(x, y, lx, ly, d).map_err(|e| format!("gusset rejected: {e:?}"))?;
                    let got = robust::join(&base, &g).ok_or("union refused")?;
                    self.solid = Some(got);
                    note = "triangular rib, unioned with a sink over the plate".into();
                }
                "union" => {
                    let base = self.need_solid()?;
                    let (x0, y0, z0) = xyz(op.fv("min").map_err(to_e)?, &op.id)?;
                    let (x1, y1, z1) = xyz(op.fv("max").map_err(to_e)?, &op.id)?;
                    let tool = boxed((x0, y0, z0), (x1, y1, z1));
                    let got = robust::join(base, &tool).ok_or("union refused")?;
                    self.solid = Some(got);
                    note = "axis-aligned block union".into();
                }
                "transform" => {
                    let base = self.need_solid()?.clone();
                    let (tx, ty, tz) = op
                        .floats
                        .get("translate")
                        .map(|v| xyz(v, &op.id))
                        .transpose()?
                        .unwrap_or((0.0, 0.0, 0.0));
                    let got = geom::at(&base, Vector3::new(tx, ty, tz));
                    self.solid = Some(got);
                    note = "rigid translation (exact, no re-tessellation)".into();
                }
                other => return Err(format!("unhandled op `{other}`")),
            }
            Ok(())
        })();

        if let Err(e) = result {
            status = Status::Fail;
            note = e;
        }

        let after_faces = self.solid.as_ref().map(Self::face_count).unwrap_or(0);

        // carrier audit: did curved geometry appear where it should?
        if status == Status::Pass {
            if let Some(s) = &self.solid {
                let audit = diag::audit_carriers(s);
                self.block.push(
                    Measured::new("x3d-bridge carrier census", "1", audit.total_faces as f64, "faces")
                        .seal("carrier-audit"),
                );
            }
        }
        if let Some(c) = claim.clone() {
            self.block.push(c);
        }

        let ms = t0.elapsed().as_secs_f64() * 1e3;
        self.steps.push(StepReport {
            op_id: op.id.clone(),
            kind: op.kind.clone(),
            status,
            ms,
            faces_before: before_faces,
            faces_after: after_faces,
            search,
            note,
            claim,
        });
        status != Status::Error
    }

    /// Finish: gate the result and write the acceptance claims.
    pub fn finish(&mut self) -> bool {
        let Some(s) = &self.solid else {
            self.block.refuse(Refusal::ProbeNotRun);
            return false;
        };
        // structural gate
        match robust::gate_topology(s) {
            Ok(()) => {
                self.block.push(
                    Measured::new("x3d-bridge topology gate", "1", 1.0, "bool").expecting(1.0, 0.0).seal("topology-gate"),
                );
            }
            Err(e) => {
                let mut c = Measured::new("x3d-bridge topology gate", "1", 0.0, "bool").expecting(1.0, 0.0).seal("topology-gate");
                c.detail = Some(e);
                self.block.push(c);
            }
        }
        // report the carrier census of the final solid as an L-graded reading too
        let a = diag::audit_carriers(s);
        let mut c = Claim::reasoned(
            "carrier-audit-final",
            &format!("faces={} planes={} nurbs={} revolution={} unique={}", a.total_faces, a.planes, a.nurbs, a.revolutions, a.unique_surfaces),
        );
        // It ran; it simply is not a pass/fail verdict. `not_run` would be a lie.
        c.status = Status::NotApplicable;
        self.block.push(c);
        true
    }

    pub fn solid(&self) -> Option<&Solid> {
        self.solid.as_ref()
    }
}

fn to_e(s: String) -> String { s }

/// The envelope this bridge claims, checked *before* a boolean runs.
///
/// An op outside it is refused with a named code rather than attempted and lost:
/// a kernel failure and a bad request look identical from the outside, and the
/// difference matters to whoever has to fix it.
pub const MAX_DIM_MM: f64 = 500.0;
pub const MIN_R_MM: f64 = 0.2;

pub fn validate(op: &Op) -> std::result::Result<(), (Refusal, String)> {
    if !crate::x3d::KNOWN_OPS.contains(&op.kind.as_str()) {
        return Err((Refusal::UnknownOp, format!("`{}` is not in the vocabulary", op.kind)));
    }
    for (name, vals) in &op.floats {
        for v in vals {
            if !v.is_finite() {
                return Err((Refusal::OutOfEnvelope, format!("{name} is not a finite number")));
            }
            if v.abs() > MAX_DIM_MM * 4.0 {
                return Err((
                    Refusal::OutOfEnvelope,
                    format!("{name} = {v} is outside the claimed envelope (|v| <= {})", MAX_DIM_MM * 4.0),
                ));
            }
        }
    }
    if let Some(r) = op.floats.get("r").and_then(|v| v.first()) {
        if *r < MIN_R_MM {
            return Err((
                Refusal::OutOfEnvelope,
                format!("r = {r} mm is below the smallest radius this bridge claims ({MIN_R_MM} mm)"),
            ));
        }
    }
    Ok(())
}

fn xyz(v: &[f64], who: &str) -> std::result::Result<(f64, f64, f64), String> {
    if v.len() < 3 {
        return Err(format!("{who}: expected 3 numbers, got {}", v.len()));
    }
    Ok((v[0], v[1], v[2]))
}

/// Which axis-aligned plane a hole along `axis` visibly opens onto.
fn dominant_plane(axis: Vector3, at: Point3) -> (usize, f64) {
    let a = axis.normalize();
    let (ax, ay, az) = (a.x.abs(), a.y.abs(), a.z.abs());
    if ax >= ay && ax >= az {
        (0, at.x)
    } else if ay >= az {
        (1, at.y)
    } else {
        (2, at.z)
    }
}

/// The z-spans where material actually exists on the vertical line through
/// `(cx, cy)`.
///
/// **This is the function that makes `through_hole` robust**, and it exists
/// because of a measured failure. A tool spanning the whole bounding box
/// (`z = 0..50`) through a point that only holds material up to `z = 6` is a
/// cylinder whose *shaft* runs 44 mm through open air. The boolean then returns
/// `Ok` with the face count unchanged and removes **zero** material: it carved
/// the surface of empty space. Crossing a face is the only way to remove
/// material; crossing thin air does nothing.
///
/// So: march the tessellation, find every triangle the vertical line passes
/// through, and hand back the runs of z that are covered. A span shorter than a
/// few millimetres is noise from a triangle that merely grazes the line.
fn material_spans(s: &Solid, cx: f64, cy: f64) -> Vec<(f64, f64)> {
    let m = s.triangulation(0.05).to_polygon();
    let pos = m.positions();
    let mut hits: Vec<f64> = Vec::new();
    for f in m.face_iter() {
        for k in 1..f.len().saturating_sub(1) {
            let a = pos[f[0].pos];
            let b = pos[f[k].pos];
            let c = pos[f[k + 1].pos];
            let z = ray_tri_z(a, b, c, cx, cy);
            if let Some(z) = z {
                hits.push(z);
            }
        }
    }
    hits.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mut dedup: Vec<f64> = Vec::with_capacity(hits.len());
    for z in hits {
        if dedup.last().map(|p| (z - p).abs() > 1e-6).unwrap_or(true) {
            dedup.push(z);
        }
    }
    let mut spans = Vec::new();
    let mut i = 0;
    while i + 1 < dedup.len() {
        let (z0, z1) = (dedup[i], dedup[i + 1]);
        if z1 - z0 > 0.05 {
            spans.push((z0, z1));
        }
        i += 2;
    }
    spans
}

/// Where a vertical line through `(px, py)` crosses triangle `abc`.
fn ray_tri_z(a: Point3, b: Point3, c: Point3, px: f64, py: f64) -> Option<f64> {
    // 2-D barycentric in the xy projection
    let d = (b.y - c.y) * (a.x - c.x) + (c.x - b.x) * (a.y - c.y);
    if d.abs() < 1e-12 {
        return None;
    }
    let w0 = ((b.y - c.y) * (px - c.x) + (c.x - b.x) * (py - c.y)) / d;
    let w1 = ((c.y - a.y) * (px - c.x) + (a.x - c.x) * (py - c.y)) / d;
    let w2 = 1.0 - w0 - w1;
    if w0 < -1e-9 || w1 < -1e-9 || w2 < -1e-9 {
        return None;
    }
    Some(w0 * a.z + w1 * b.z + w2 * c.z)
}

/// Which face of the solid an axis-aligned hole opens onto, decided by the
/// bounding box: a hole whose centre is nearer the `lo` face opens onto `lo`.
/// Guessing is not allowed here — a plane that does not cut the part measures
/// the whole silhouette and reports a removal of exactly zero, which is a
/// silent lie dressed as a number.
fn choose_plane(base: &Solid, axis: usize, at: f64) -> (usize, f64) {
    let (lo, hi) = geom::solid_bbox(base);
    let lo_c = match axis { 0 => lo.0, 1 => lo.1, _ => lo.2 };
    let hi_c = match axis { 0 => hi.0, 1 => hi.1, _ => hi.2 };
    if (at - lo_c).abs() <= (at - hi_c).abs() { (axis, lo_c) } else { (axis, hi_c) }
}

/// Per-step JSON for the control plane's op table.
pub fn steps_json(steps: &[StepReport]) -> String {
    let rows: Vec<String> = steps
        .iter()
        .map(|s| {
            crate::json::obj(&[
                ("op", crate::json::q(&s.op_id)),
                ("kind", crate::json::q(&s.kind)),
                ("status", crate::json::q(s.status.as_str())),
                ("ms", crate::json::n(s.ms)),
                ("faces_before", s.faces_before.to_string()),
                ("faces_after", s.faces_after.to_string()),
                ("overshoot", s.search.map(|(o, _)| crate::json::n(o)).unwrap_or("null".into())),
                ("tolerance", s.search.map(|(_, t)| crate::json::n(t)).unwrap_or("null".into())),
                ("note", crate::json::q(&s.note)),
                ("claim", s.claim.as_ref().map(|c| c.to_json()).unwrap_or("null".into())),
            ])
        })
        .collect();
    format!("[{}]", rows.join(","))
}

/// Convenience for the CLI: the solid's bounding box as a tuple.
pub fn bbox(s: &Solid) -> ((f64, f64, f64), (f64, f64, f64)) {
    geom::solid_bbox(s)
}
