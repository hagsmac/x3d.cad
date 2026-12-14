# Review — 2026-12-11

A final pass over the bridge before packaging. Found and fixed 6 defects; the
last two were the serious ones, because both are cases of *the tool agreeing with
itself*.

## Fixed

| # | defect | how it was found | fix |
|---|---|---|---|
| 1 | `main.rs` had **six unreachable match arms** left by an earlier duplicate restore; the live `run` path silently skipped the XML and re-parse witnesses | `cargo build` emitted 6 `unreachable pattern` warnings | `main.rs` rewritten; every subcommand appears exactly once |
| 2 | The scene's own `<meta name='title'>` was parsed and thrown away | dead-code warning on `Scene.title` | parsed and used as the output title |
| 3 | The **acceptance gate only checked the first claim per witness name**, so a run with three area witnesses and the third red passed | ran the deliberately-red tape and saw exit `0` | every claim with a required name is checked; `WITNESS_RED` added as a distinct refusal |
| 4 | `REQUIRED` omitted the measurement witnesses entirely — the gate could not see a red `boss-crown` | same run | `CONDITIONAL` list: `area-exact`, `boss-crown`, `bbox-drift` must be green if they ran |
| 5 | Control C7 used 900 mm against a 2000 mm cap, so it "passed" while proving nothing, and its detail text lied about it | the gate reported `PROBE_NOT_RUN` on a green run | value is now `8 × MAX_DIM_MM`; detail string prints the real numbers |
| 6 | `carrier-audit-final` was graded `not_run`, which is false — it ran, it simply is not a verdict | reasoning about the status axis | `not_applicable` |
| 7 | **`plate` and `pin` were advertised in `KNOWN_OPS` but had no handler** — they fell through to `unhandled op`. A vocabulary that promises more than the executor delivers is the exact failure the trap list exists to prevent | a script that cross-checked `KNOWN_OPS` against the `match` arms in `run()` | both implemented; `pin` stands alone as a base op or unions onto material like `boss`; the cross-check is now a routine step |

## Advances since the last delivery

* **The gate is real.** `run` exits `1` when a required witness is red. The
  L-bracket exits `1` on `boss-crown`; the plate exits `0` with 20 C-claims.
    This is the difference between a dashboard and a check.
* **Eight controls on every run**, each feeding a wrong thing to the machinery
  that must reject it — including a control that *must pass* (`gate-accepts-
  measured`), because a control that fails when the code is right is also a bug.
* **Envelope validation before any boolean** (`UNKNOWN_OP`, `OUT_OF_ENVELOPE`,
  minimum radius 0.2 mm) — a bad request and a kernel failure no longer look
  identical from the outside.
* **Zero compiler warnings** across the bridge (the only remaining notice is a
  pre-existing future-incompat in an upstream crate).
* **`examples/union_witness.rs`** in the parent crate: the two-row reproduction
  of the pad-deleting union, runnable in ~20 s, with the numbers in the header.
* **The UI shows the verdict**: a gate pill in the top bar, a GREEN / NOT GREEN
  banner, and the eight control rows, so a reader sees *why* to trust the table
  below it.
* Verified this pass: 4 unit tests pass · `selftest` control passes · 8/8 controls
  green on both runs · all four `.x3d` files well-formed under Python
  `ElementTree` · all six JSON artefacts parse · `out/`'s subject hash matches
  `src/`'s (no stale artefact) · all 13 op kinds in `KNOWN_OPS` have a handler
  (checked by script, not by eye).

## Known, documented, not fixed

* The stadium `slot` does not build on monstertruck 0.4.3 in any of three
  arrangements; it stays in the tape, red. README failure mode 8.
* The `chamfer` in the shipped tape refuses on the 127-face solid while the same
  op succeeds on the bare 8-face L-bracket. Recorded as a step failure, not
  investigated further.
* Well-formedness is not X3D **validity**. No X3D validator was run; that is
  stated in the loss receipt at grade `S`, not implied away.
* `LoomBlock.subject_sha256` holds an FNV-1a digest, not SHA-256. It is a
  subject *binding*, and the field name is the Loom's, not a claim about the
  algorithm.
