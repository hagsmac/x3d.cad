# What is in this zip

**`monstertruck-lab/`** — two deliverables on one kernel.

## Start here

| file | why |
|---|---|
| `x3d-bridge/README.md` | the control plane: the loop, the 11 failure modes, the gate, the op vocabulary, how to tinker |
| `x3d-bridge/REVIEW.md` | what was found and fixed in the final review pass |
| `x3d-bridge/control-plane.standalone.html` | **open this first** — the full UI with a run baked in, no server needed |
| `x3d-bridge/control-plane.baseline.html` | the same UI on a run where every claim passes |
| `x3d-bridge/out/bridge.x3d` | the written-back scene: instruction tape + geometry + claims + HUD + filmstrip. Open in X_ITE or any v4 host. |
| `README.md` (root) | the original 498-line CAD field guide (§10 "Measurement lies" is the foundation this bridge rests on) |
| `out/bracket.html` | the earlier interactive bracket viewer |

## Build and run

```sh
cd monstertruck-lab
cargo build --release -p x3d-bridge
./target/release/x3d-bridge selftest                                    # controls must pass
./target/release/x3d-bridge inspect x3d-bridge/src/bridge.x3d           # look before you cut
./target/release/x3d-bridge run     x3d-bridge/src/plate.x3d out-plate  # green baseline, exit 0
./target/release/x3d-bridge run     x3d-bridge/src/bridge.x3d out       # red run, exit 1
cargo run --release --example union_witness                             # the 2-row reproduction
```

`out/bridge.x3d` is the reviewable artefact. The HTML pages are fallback
viewports (Loom law 40) and say so on the page.

## The one result worth reading first

```
plate 80x40x8 + pad      shells 1  faces 23  crown  63.515 / 63.617  pad survived
L-bracket     + pad      shells 1  faces 25  crown   0.000 / 63.617  PAD DELETED
```

Both unions returned `Ok`. Both are one closed shell. Both have more faces than
they started with. Only projected area on the pad's own top plane tells them
apart — which is why the bridge gates on measurements, not on the kernel's return
value.

## Prebuilt binaries

`bin/` holds 32 stripped Linux x86_64 release binaries, including `x3d-bridge`
and `union_witness`, so you can run everything before compiling. They are a
convenience: the source is the artefact, and `cargo build --release` from the
repo root reproduces all of them. See `bin/README.md` for the platform caveat.

## Excluded from the zip

`target/` (1.4 GB of intermediate build artefacts) and `.tmp/` (a required TMPDIR,
empty). The 75 MB of finished binaries you might actually want are kept in `bin/`
instead. A cold build of the bridge took ~25 minutes on this machine under load;
a warm rebuild takes seconds.

## Not fixed, and said out loud

The stadium `slot` will not build on monstertruck 0.4.3 (three arrangements
tried); it stays in the tape, red. X3D *validity* was never checked — only
well-formedness — and that gap is in the loss receipt at grade `S`.
