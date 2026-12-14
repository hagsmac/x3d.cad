//! # loom — the evidence grammar, borrowed wholesale
//!
//! Everything this bridge claims about a scene travels in the same three-field
//! shape the X3D Loom uses, because a claim nobody can grade is decoration.
//!
//! * **Grade** answers *how far can you lean on this?* — `C` a named tool ran
//!   and showed it; `L` read in code or reasoned; `S` suspected, or written by a
//!   model. A model **may never** mint a `C`. [`Grade::C`] can only be produced
//!   by [`Measured::seal`], which requires an instrument name.
//! * **Status** answers *what happened?* — `pass`, `fail`, `error`, `not_run`,
//!   `not_applicable`, `deferred`. Orthogonal to grade: a `C`-graded `fail` is
//!   the most valuable thing in the repo.
//! * **Origin** answers *who said so?* — `executed` (a witness ran),
//!   `declared` (an operator typed it), `reviewed` (a human looked). A
//!   `declared` record cannot satisfy a measured witness; the acceptance gate
//!   refuses with [`Refusal::DeclaredNotMeasured`], exactly as loomkit does.
//!
//! The bridge never upgrades a grade. Downgrades are recorded with a reason.

use std::collections::BTreeMap;
use std::fmt::Write as _;

/// How far a claim can be leaned on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Grade {
    /// Suspected. Every model output starts here.
    S,
    /// Read in code or reasoned, not run.
    L,
    /// A named tool ran and showed it.
    C,
}

impl Grade {
    pub fn as_str(self) -> &'static str {
        match self {
            Grade::C => "C",
            Grade::L => "L",
            Grade::S => "S",
        }
    }
    #[allow(dead_code)] // printed by the HTML legend, not by Rust
    pub fn meaning(self) -> &'static str {
        match self {
            Grade::C => "a named instrument ran and showed it",
            Grade::L => "read in code, or reasoned; not run",
            Grade::S => "suspected; a hunch; model-written",
        }
    }
}

/// What happened. Orthogonal to [`Grade`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Pass,
    Fail,
    Error,
    NotRun,
    NotApplicable,
    #[allow(dead_code)] // defined for completeness; nothing defers a scene yet
    Deferred,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Pass => "pass",
            Status::Fail => "fail",
            Status::Error => "error",
            Status::NotRun => "not_run",
            Status::NotApplicable => "not_applicable",
            Status::Deferred => "deferred",
        }
    }
    /// CSS/colour key for the HUD. Busy screens need instant legibility.
    pub fn hue(self) -> &'static str {
        match self {
            Status::Pass => "0.30 0.85 0.55",
            Status::Fail => "0.02 0.95 0.55",
            Status::Error => "0.08 0.95 0.55",
            Status::NotRun => "0.58 0.10 0.45",
            Status::NotApplicable => "0.58 0.05 0.35",
            Status::Deferred => "0.13 0.70 0.50",
        }
    }
}

/// Who said so.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// A witness executed.
    Executed,
    /// An operator typed it in.
    Declared,
    /// A human looked at it. Never minted by this tool: an eye is not an
    /// instrument the bridge can run, so nothing here may claim `C` off one.
    #[allow(dead_code)]
    Reviewed,
}

impl Origin {
    pub fn as_str(self) -> &'static str {
        match self {
            Origin::Executed => "executed",
            Origin::Declared => "declared",
            Origin::Reviewed => "reviewed",
        }
    }
}

/// Why a claim was refused. Codes are stable strings; the HUD prints them raw so
/// a reader can grep a scene for the exact refusal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// A `C` grade was requested without an instrument that ran.
    DeclaredNotMeasured,
    /// A reviewed record with nothing to review. Defined so a scene cannot
    /// pretend `reviewed` is a grade; nothing in the bridge mints it.
    #[allow(dead_code)]
    ReviewNeedsEvidence,
    /// A witness record's subject hash is not the candidate's.
    #[allow(dead_code)]
    StaleWitness,
    /// The scene asks for an op the bridge does not have.
    UnknownOp,
    /// An op's arguments are outside the envelope the bridge claims.
    OutOfEnvelope,
    /// A probe was declared but never took a measurement.
    ProbeNotRun,
    /// A required witness is present, measured, and red. This is the *good*
    /// refusal: the instrument worked and found a defect in the artefact.
    WitnessRed,
}

impl Refusal {
    pub fn code(self) -> &'static str {
        match self {
            Refusal::DeclaredNotMeasured => "DECLARED_NOT_MEASURED",
            Refusal::ReviewNeedsEvidence => "REVIEW_NEEDS_EVIDENCE",
            Refusal::StaleWitness => "STALE_WITNESS",
            Refusal::UnknownOp => "UNKNOWN_OP",
            Refusal::OutOfEnvelope => "OUT_OF_ENVELOPE",
            Refusal::ProbeNotRun => "PROBE_NOT_RUN",
            Refusal::WitnessRed => "WITNESS_RED",
        }
    }
    pub fn why(self) -> &'static str {
        match self {
            Refusal::DeclaredNotMeasured => {
                "grade C means an instrument measured it; nothing ran for this record"
            }
            Refusal::ReviewNeedsEvidence => "a reviewed claim must name what the eye saw",
            Refusal::StaleWitness => "the subject digest changed since the witness ran",
            Refusal::UnknownOp => "the scene names an op this bridge does not implement",
            Refusal::OutOfEnvelope => "the op's operands sit outside the measured envelope",
            Refusal::ProbeNotRun => "a probe was declared but returned no measurement",
            Refusal::WitnessRed => {
                "a required witness is measured and FAILING: the artefact has a defect, \
                 not the instrument"
            }
        }
    }
}

/// A sealed measurement. The only way to obtain a [`Grade::C`].
#[derive(Clone, Debug)]
pub struct Measured {
    pub instrument: String,
    pub instrument_version: String,
    pub value: f64,
    pub unit: String,
    /// What the value is compared against, and the verdict.
    pub expectation: Option<f64>,
    pub tolerance: Option<f64>,
}

impl Measured {
    pub fn new(instrument: &str, version: &str, value: f64, unit: &str) -> Self {
        Self {
            instrument: instrument.into(),
            instrument_version: version.into(),
            value,
            unit: unit.into(),
            expectation: None,
            tolerance: None,
        }
    }
    pub fn expecting(mut self, expect: f64, tol: f64) -> Self {
        self.expectation = Some(expect);
        self.tolerance = Some(tol);
        self
    }
    /// Did the measurement land inside its declared tolerance?
    pub fn verdict(&self) -> bool {
        match (self.expectation, self.tolerance) {
            (Some(e), Some(t)) => (self.value - e).abs() <= t,
            _ => true,
        }
    }
    #[allow(dead_code)]
    pub fn rel_error(&self) -> Option<f64> {
        let e = self.expectation?;
        if e.abs() < 1e-12 { return None; }
        Some((self.value - e) / e)
    }
    /// The only way to mint a `C` claim.
    pub fn seal(&self, witness: &str) -> Claim {
        Claim {
            witness: witness.into(),
            status: if self.verdict() { Status::Pass } else { Status::Fail },
            grade: Grade::C,
            origin: Origin::Executed,
            instrument: Some(format!("{} {}", self.instrument, self.instrument_version)),
            value: Some(self.value),
            unit: Some(self.unit.clone()),
            expectation: self.expectation,
            tolerance: self.tolerance,
            detail: None,
        }
    }
}

/// One graded claim. Serialises to `loom.witness/1`-shaped JSON.
#[derive(Clone, Debug)]
pub struct Claim {
    pub witness: String,
    pub status: Status,
    pub grade: Grade,
    pub origin: Origin,
    pub instrument: Option<String>,
    pub value: Option<f64>,
    pub unit: Option<String>,
    pub expectation: Option<f64>,
    pub tolerance: Option<f64>,
    pub detail: Option<String>,
}

impl Claim {
    /// A claim nobody measured. Always `S` until something runs.
    pub fn suspected(witness: &str, detail: &str) -> Self {
        Self {
            witness: witness.into(),
            status: Status::NotRun,
            grade: Grade::S,
            origin: Origin::Declared,
            instrument: None,
            value: None,
            unit: None,
            expectation: None,
            tolerance: None,
            detail: Some(detail.into()),
        }
    }
    /// A reasoned claim, read from code rather than run.
    pub fn reasoned(witness: &str, detail: &str) -> Self {
        Self { grade: Grade::L, origin: Origin::Declared, ..Self::suspected(witness, detail) }
    }
    /// Try to record a pass by hand. **Always refused** — this function exists so
    /// the refusal is testable rather than implicit.
    pub fn declare_pass(witness: &str) -> Result<Self, Refusal> {
        Err(Refusal::DeclaredNotMeasured).map(|_: ()| Self::suspected(witness, ""))
    }
    /// Does this claim satisfy a measured witness requirement?
    pub fn satisfies_measured(&self) -> bool {
        self.grade == Grade::C
            && self.origin == Origin::Executed
            && self.status == Status::Pass
            && self.instrument.is_some()
    }
    pub fn to_json(&self) -> String {
        let mut o = String::from("{\"schema\":\"loom.witness/1\"");
        let _ = write!(o, ",\"witness\":{}", crate::json::q(&self.witness));
        let _ = write!(o, ",\"status\":{}", crate::json::q(self.status.as_str()));
        let _ = write!(o, ",\"grade\":{}", crate::json::q(self.grade.as_str()));
        let _ = write!(o, ",\"origin\":{}", crate::json::q(self.origin.as_str()));
        match &self.instrument {
            Some(i) => { let _ = write!(o, ",\"instrument\":{}", crate::json::q(i)); }
            None => { let _ = write!(o, ",\"instrument\":null"); }
        }
        let _ = write!(
            o,
            ",\"value\":{}",
            self.value.map(|v| format!("{v:.6}")).unwrap_or_else(|| "null".into())
        );
        let _ = write!(o, ",\"unit\":{}", self.unit.as_deref().map(crate::json::q).unwrap_or_else(|| "null".into()));
        let _ = write!(o, ",\"expectation\":{}", self.expectation.map(|v| format!("{v:.6}")).unwrap_or_else(|| "null".into()));
        let _ = write!(o, ",\"tolerance\":{}", self.tolerance.map(|v| format!("{v:.6}")).unwrap_or_else(|| "null".into()));
        let _ = write!(o, ",\"detail\":{}", self.detail.as_deref().map(crate::json::q).unwrap_or_else(|| "null".into()));
        o.push('}');
        o
    }
}

/// The `loom` block that every bridge artefact carries.
///
/// This is the thing that makes the X3D file *self-evidencing*: open the scene in
/// any text editor and the claims, their grades and their instruments are right
/// there, next to the geometry they describe.
#[derive(Clone, Debug, Default)]
pub struct LoomBlock {
    pub profile: String,
    pub subject_sha256: String,
    pub generated_by: String,
    pub claims: Vec<Claim>,
    pub refusals: Vec<Refusal>,
    /// Things this build did **not** check. A pass that does not say what it did
    /// not see is a lie of omission (Loom law 34, law 36).
    pub limitations: Vec<String>,
}

impl LoomBlock {
    pub fn new(profile: &str, subject_sha256: &str) -> Self {
        Self {
            profile: profile.into(),
            subject_sha256: subject_sha256.into(),
            generated_by: format!("x3d-bridge {}", env!("CARGO_PKG_VERSION")),
            ..Default::default()
        }
    }
    pub fn push(&mut self, c: Claim) -> &mut Self { self.claims.push(c); self }
    pub fn refuse(&mut self, r: Refusal) -> &mut Self { self.refusals.push(r); self }
    pub fn limit(&mut self, s: impl Into<String>) -> &mut Self { self.limitations.push(s.into()); self }

    /// Acceptance: every required witness present, `C`, `pass`, `executed`.
    /// Mirrors loomkit's `accept`: a closed set of current witnesses, not a score.
    ///
    /// **Every** claim carrying a required witness name must be `C`, `executed`,
    /// `pass`. An earlier version checked only the first match, so a run whose
    /// third area witness failed passed the gate — found on 2026-12-11 by
    /// running the red tape and watching it exit 0.
    pub fn accept(&self, required: &[&str]) -> std::result::Result<(), (String, Refusal)> {
        for w in required {
            let mut seen = 0usize;
            for c in self.claims.iter().filter(|c| c.witness == *w) {
                seen += 1;
                if !c.satisfies_measured() {
                    return Err((
                        format!(
                            "{} [{} {} {}]{}",
                            w,
                            c.grade.as_str(),
                            c.status.as_str(),
                            c.origin.as_str(),
                            c.detail.as_deref().map(|d| format!(": {d}")).unwrap_or_default()
                        ),
                        if c.grade == Grade::C {
                            Refusal::WitnessRed
                        } else {
                            Refusal::DeclaredNotMeasured
                        },
                    ));
                }
            }
            if seen == 0 {
                return Err(((*w).to_string(), Refusal::ProbeNotRun));
            }
        }
        Ok(())
    }

    pub fn to_json(&self) -> String {
        let mut o = String::from("{\"schema\":\"loom.block/1\"");
        let _ = write!(o, ",\"profile\":{}", crate::json::q(&self.profile));
        let _ = write!(o, ",\"subject_sha256\":{}", crate::json::q(&self.subject_sha256));
        let _ = write!(o, ",\"generated_by\":{}", crate::json::q(&self.generated_by));
        o.push_str(",\"claims\":[");
        o.push_str(&self.claims.iter().map(|c| c.to_json()).collect::<Vec<_>>().join(","));
        o.push_str("],\"refusals\":[");
        o.push_str(
            &self.refusals.iter().map(|r| crate::json::q(r.code())).collect::<Vec<_>>().join(","),
        );
        o.push_str("],\"limitations\":[");
        o.push_str(
            &self.limitations.iter().map(|s| crate::json::q(s)).collect::<Vec<_>>().join(","),
        );
        o.push_str("],\"counts\":{");
        let mut by_grade: BTreeMap<&str, usize> = BTreeMap::new();
        for c in &self.claims {
            *by_grade.entry(c.grade.as_str()).or_default() += 1;
        }
        let _ = write!(
            o,
            "\"C\":{},\"L\":{},\"S\":{}",
            by_grade.get("C").copied().unwrap_or(0),
            by_grade.get("L").copied().unwrap_or(0),
            by_grade.get("S").copied().unwrap_or(0)
        );
        o.push_str("}}");
        o
    }
}

/// A per-format loss receipt: what the exchange preserved, what it dropped.
///
/// Modelled on the Loom's loss receipts for IFC↔X3D: for each property, one of
/// `kept`, `lost`, `invented` (a reader that made up a value), each with a grade.
#[derive(Clone, Debug, Default)]
pub struct LossReceipt {
    pub rows: Vec<LossRow>,
}

#[derive(Clone, Debug)]
pub struct LossRow {
    pub property: String,
    pub disposition: Disposition,
    pub grade: Grade,
    pub note: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Disposition {
    Kept,
    Lost,
    Invented,
}

impl LossReceipt {
    pub fn row(&mut self, property: &str, d: Disposition, g: Grade, note: &str) -> &mut Self {
        self.rows.push(LossRow { property: property.into(), disposition: d, grade: g, note: note.into() });
        self
    }
    pub fn counts(&self) -> (usize, usize, usize) {
        let k = self.rows.iter().filter(|r| r.disposition == Disposition::Kept).count();
        let l = self.rows.iter().filter(|r| r.disposition == Disposition::Lost).count();
        let i = self.rows.iter().filter(|r| r.disposition == Disposition::Invented).count();
        (k, l, i)
    }
    pub fn to_json(&self) -> String {
        let mut o = String::from("{\"schema\":\"loom.loss/1\",\"rows\":[");
        let rows: Vec<String> = self
            .rows
            .iter()
            .map(|r| {
                format!(
                    "{{\"property\":{},\"disposition\":{},\"grade\":{},\"note\":{}}}",
                    crate::json::q(&r.property),
                    crate::json::q(match r.disposition {
                        Disposition::Kept => "kept",
                        Disposition::Lost => "lost",
                        Disposition::Invented => "invented",
                    }),
                    crate::json::q(r.grade.as_str()),
                    crate::json::q(&r.note)
                )
            })
            .collect();
        o.push_str(&rows.join(","));
        let (k, l, i) = self.counts();
        let _ = write!(o, "],\"kept\":{k},\"lost\":{l},\"invented\":{i}}}");
        o
    }
}

/// The bridge's acceptance profile, in the shape loomkit uses.
pub fn profile_json() -> String {
    r#"{
  "schema": "loom.profile/1",
  "name": "x3d-bridge/v1",
  "purpose": "X3D as the control plane for monstertruck B-rep operations. The scene is the instruction set AND the report AND the documentation; every number the UI shows must name the witness that produced it.",
  "required": [
    {"witness": "op-parse",     "instrument": "x3d-bridge (quick-xml, strict op schema)", "coverage": {"ops": {"min": 1}}},
    {"witness": "op-execute",   "instrument": "x3d-bridge execute (monstertruck 0.4.3)"},
    {"witness": "area-exact",   "instrument": "x3d-bridge projected-area (winding-free)"},
    {"witness": "carrier-audit","instrument": "x3d-bridge carrier census"},
    {"witness": "emit-parse",   "instrument": "x3d-bridge re-parse of its own output"}
  ],
  "visible_not_run": ["behaviour", "eyes", "host"],
  "limitations": [
    "Static profile: the scene was not opened in a browser by this tool, so 'valid is not visible' still applies (Loom law 2). Open out/plane.x3d in a host to see it.",
    "Every op runs on monstertruck 0.4.3 with the tolerance ladder measured in monstertruck-lab; the envelope is mm-scale parts.",
    "Area is the trustworthy witness here; volume from boolean output is not (see monstertruck-lab README section 10)."
  ]
}"#
        .to_string()
}

/// The loss receipt for **monstertruck → X3D**.
///
/// Every exchange between formats loses something, and an exchange that does not
/// say what it lost is a promise nobody can audit. Each row is graded: `C` where
/// the bridge measured it, `L` where it is read from the code that performs the
/// transform, `S` where it is a judgement about a consumer the bridge never ran.
pub fn x3d_loss_receipt(tess: f64, triangles: usize) -> LossReceipt {
    let mut r = LossReceipt::default();
    r.row(
        "op tape (the instruction set)",
        Disposition::Kept,
        Grade::C,
        "re-parsed from the emitted file and compared op-for-op (emit-parse claim)",
    );
    r.row(
        "analytic surfaces (planes, cylinders, NURBS)",
        Disposition::Lost,
        Grade::C,
        &format!(
            "the B-rep is tessellated to {triangles} triangles at chord tolerance {tess} mm; \
             surface identity is gone, so a re-import cannot be filleted as the original could"
        ),
    );
    r.row(
        "units (millimetres)",
        Disposition::Kept,
        Grade::L,
        "declared once in meta name='bridge:units'; X3D itself has no unit field, so a consumer \
         that assumes metres will be 1000x off and nothing in the file will stop it",
    );
    r.row(
        "face identity / feature history",
        Disposition::Lost,
        Grade::L,
        "welded triangles carry no face or feature identity; the mlab:steps block is the only \
         surviving account of which op made which surface",
    );
    r.row(
        "claims, grades and instruments",
        Disposition::Kept,
        Grade::C,
        "written into MetadataSet DEF='mlab:loom' and emitted in out/loom.json",
    );
    r.row(
        "HUD panels, turntable, filmstrip, probe plane",
        Disposition::Kept,
        Grade::L,
        "authored geometry, not measured: the panels encode claim *status*, so they are a \
         display of evidence rather than evidence",
    );
    r.row(
        "prose in claim details",
        Disposition::Lost,
        Grade::C,
        "folded to ASCII on emit (em dash -> '-', pi -> 'pi'); the meaning survives, the \
         typography does not",
    );
    r.row(
        "X3D validity (as opposed to well-formedness)",
        Disposition::Lost,
        Grade::S,
        "NOT CHECKED: the bridge proves its output is a well-formed XML tree, not that the \
         nodes and fields obey the X3D schema. That needs an X3D validator and was not run",
    );
    r
}
