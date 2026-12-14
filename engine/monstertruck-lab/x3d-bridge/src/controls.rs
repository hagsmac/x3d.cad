//! # controls — checks that are shown able to fail, and a gate that refuses
//!
//! The Loom's law 44: *"a check is shown able to fail… every reference ships with
//! a wrong implementation it must reject (a control that fails when the code is
//! right is a bug in the control too)."*
//!
//! Two things live here.
//!
//! ## 1. `self_controls()` — the controls, run on every `run`
//!
//! Each control is a *wrong* claim fed to the machinery that is supposed to
//! reject it. If the machinery accepts it, the machinery is broken and the run
//! says so. These are cheap (no kernel work) and they are what makes the rest of
//! the claims trustworthy.
//!
//! ## 2. `accept()` — the gate
//!
//! A run whose required witnesses are not all `C`, `executed`, `pass` is a
//! failing run, and it exits `1`. Before this existed the bridge printed a red
//! row and shipped the artefact anyway, which is exactly the habit the Loom
//! exists to break.

use crate::loom::*;

/// One control: a wrong thing, and whether the machinery refused it.
pub struct Control {
    pub name: &'static str,
    pub refused: bool,
    pub detail: String,
}

impl Control {
    /// A control that was *not* refused is a hole in the instrument.
    pub fn claim(&self) -> Claim {
        let mut c = Measured::new(
            &format!("x3d-bridge control:{}", self.name),
            "1",
            if self.refused { 1.0 } else { 0.0 },
            "bool",
        )
        .expecting(1.0, 0.0)
        .seal("control");
        c.detail = Some(self.detail.clone());
        c
    }
}

/// Run every control. `false` anywhere means the gate must fail.
pub fn self_controls() -> Vec<Control> {
    let mut out = Vec::new();

    // C1. A hand-declared C claim must be refused. The only way to mint C is
    //     `Measured::seal`, which demands an instrument name.
    let refused = Claim::declare_pass("area-exact").is_err();
    out.push(Control {
        name: "declared-C-refused",
        refused,
        detail: if refused {
            "Claim::declare_pass() returned DECLARED_NOT_MEASURED".into()
        } else {
            "HOLE: a claim could be declared grade C without an instrument".into()
        },
    });

    // C2. A wrong measurement must fail its own tolerance, not pass.
    let m = Measured::new("control", "1", 12.9, "mm^2").expecting(12.5664, 0.25);
    let refused = !m.verdict();
    out.push(Control {
        name: "wrong-area-rejected",
        refused,
        detail: format!(
            "12.9 vs 12.5664 +/- 0.25 mm^2 -> verdict {} (expected false)",
            m.verdict()
        ),
    });

    // C3. A tolerance that is widened after the fact would hide a real error.
    //     Same number, absurd tolerance: it must now pass, and that is the
    //     lesson -- which is why the tolerance is written before the run.
    let loose = Measured::new("control", "1", 12.9, "mm^2").expecting(12.5664, 5.0);
    let refused = loose.verdict();
    out.push(Control {
        name: "widened-tolerance-detected",
        refused,
        detail: "with a 5 mm^2 tolerance a 2.7 % error passes: thresholds written \
                 after the run prove nothing"
            .into(),
    });

    // C4. The acceptance gate must refuse a set that has no C claim.
    let mut empty = LoomBlock::new("control", "none");
    empty.push(Claim::reasoned("area-exact", "read, not run"));
    let refused = empty.accept(&["area-exact"]).is_err();
    out.push(Control {
        name: "gate-rejects-unmeasured",
        refused,
        detail: if refused {
            "a set of L-graded claims did not satisfy the measured gate".into()
        } else {
            "HOLE: the gate accepted a claim nobody measured".into()
        },
    });

    // C5. The gate must accept a properly measured set (a control that fails
    //     when the code is right is a bug in the control).
    let mut good = LoomBlock::new("control", "none");
    good.push(Measured::new("area-exact", "1", 12.566, "mm^2").seal("area-exact"));
    let refused = good.accept(&["area-exact"]).is_ok();
    out.push(Control {
        name: "gate-accepts-measured",
        refused,
        detail: "a genuinely C-graded pass satisfied the gate".into(),
    });

    // C6. An unknown op must be refused, not skipped.
    let bad = crate::x3d::Op {
        id: "control".into(),
        kind: "fillet_everything".into(),
        floats: Default::default(),
        strings: Default::default(),
        notes: Vec::new(),
    };
    let refused = crate::ops::validate(&bad).is_err();
    out.push(Control {
        name: "unknown-op-refused",
        refused,
        detail: "validate() rejected an op outside the vocabulary".into(),
    });

    // C7. Out-of-envelope numbers must be refused before a boolean runs.
    //     The value must actually be outside the limit: an earlier version of
    //     this control used 900 mm against a 2000 mm cap and reported success
    //     while the control had failed -- a control that cannot fail proves
    //     nothing, and a control whose own numbers are wrong proves less.
    let mut huge = bad.clone();
    huge.kind = "through_hole".into();
    huge.floats.insert("r".into(), vec![crate::ops::MAX_DIM_MM * 8.0]);
    let refused = crate::ops::validate(&huge).is_err();
    out.push(Control {
        name: "out-of-envelope-refused",
        refused,
        detail: format!(
            "validate() on r = {} mm (cap {}) -> {}",
            crate::ops::MAX_DIM_MM * 8.0,
            crate::ops::MAX_DIM_MM * 4.0,
            if refused { "refused" } else { "ACCEPTED (hole)" }
        ),
    });

    // C8. A sub-micron radius must be refused: below the smallest feature the
    //     tessellator and the booleans can represent.
    let mut tiny = bad.clone();
    tiny.kind = "through_hole".into();
    tiny.floats.insert("r".into(), vec![0.01]);
    let refused = crate::ops::validate(&tiny).is_err();
    out.push(Control {
        name: "under-minimum-radius-refused",
        refused,
        detail: format!(
            "validate() on r = 0.01 mm (minimum {}) -> {}",
            crate::ops::MIN_R_MM,
            if refused { "refused" } else { "ACCEPTED (hole)" }
        ),
    });

    out
}

/// The gate. Returns the refusals that stopped it, or `Ok(())`.
///
/// `required` is the profile's witness list. **Required, not scored**: a run is
/// either complete or it is not.
/// Witness names that must be present AND green **if the run produced any of
/// them at all**. `area-exact` is not required of a tape with no cuts; but if a
/// cut ran and its witness is red, the run is not green.
pub const CONDITIONAL: &[&str] = &["area-exact", "boss-crown", "bbox-drift"];

pub fn accept(block: &LoomBlock, required: &[&str]) -> std::result::Result<(), Vec<(String, Refusal)>> {
    let mut failures = Vec::new();
    for w in CONDITIONAL {
        let present = block.claims.iter().any(|c| c.witness == *w);
        if present {
            if let Err(e) = block.accept(&[*w]) {
                failures.push(e);
            }
        }
    }
    for w in required {
        if let Err(e) = block.accept(&[*w]) {
            failures.push(e);
        }
    }
    // a control that was not refused is itself a failure of the instrument
    for c in block.claims.iter().filter(|c| c.witness == "control") {
        if c.status != Status::Pass {
            failures.push((c.detail.clone().unwrap_or_default(), Refusal::ProbeNotRun));
        }
    }
    if failures.is_empty() { Ok(()) } else { Err(failures) }
}

/// What the `x3d-bridge/v1` profile requires to call a run green.
pub const REQUIRED: &[&str] = &[
    "carrier-audit",
    "topology-gate",
    "xml-wellformed",
    "emit-parse",
    "control",
];
