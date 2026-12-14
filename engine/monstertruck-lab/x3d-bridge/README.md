# x3d-bridge — the X3D control plane for monstertruck

**A working bidirectional loop, not a mockup.** X3D is the *program*: a scene holds
an instruction tape, the B-rep kernel executes it, and the kernel writes back a
scene that carries the tape, the geometry, the interface **and** the evidence.
Run it, edit a number, run it again.

```
   src/bridge.x3d ──parse──►  op tape  ──execute──►  monstertruck B-rep
        ▲                                                    │
        │                                              measure every step
        │                                                    ▼
        │                                          loom.block/1 claims
        │                                                    │
        └──────── out/bridge.x3d  ◄────emit─────────  geometry + HUD
                  (tape + mesh + claims + filmstrip + probe plane)
```

Two artifacts, two jobs:

| file | what it is |
|---|---|
| `src/bridge.x3d` | **the source scene.** The `MetadataSet DEF='mlab:ops'` block is an instruction tape. Everything else says how to show it. |
| `out/bridge.x3d` | **the written-back scene.** Same tape, plus the tessellated part, Billboard HUD panels, a turntable, a filmstrip, the probe plane, and a `mlab:loom` MetadataSet with every claim and its grade. |
| `out/run.json` | everything the HTML control plane renders. No number reaches the page that an instrument did not write. |
| `out/loom.json` | `loom.block/1`: claims at **C / L / S**, refusals, limitations. |
| `control-plane.standalone.html` | the same UI with the run **baked in**, for a viewer with no network (Loom law 40: a fallback must say so). |
| `control-plane.baseline.html` | the green baseline run, baked. |
| `out-plate/` | the baseline run: plate + boss + two holes, every claim passing. |
| `out/mesh.json` | positions + triangle index, for the fallback viewport. |
| `control-plane.html` | the dense UI: tape browser, live 3D, claim table, step ledger, filmstrip. Software renderer; no library, no network. |

## Run it

```sh
cd monstertruck-lab
cargo build --release -p x3d-bridge
./target/release/x3d-bridge profile                                   # the acceptance profile
./target/release/x3d-bridge parse   x3d-bridge/src/bridge.x3d         # tape + traps as JSON, no kernel
./target/release/x3d-bridge inspect x3d-bridge/src/bridge.x3d         # bbox, census, area on all six planes
./target/release/x3d-bridge run     x3d-bridge/src/bridge.x3d x3d-bridge/out
./target/release/x3d-bridge run     x3d-bridge/src/plate.x3d  x3d-bridge/out-plate   # the green baseline

python3 -m http.server -d x3d-bridge 8777        # then open /control-plane.html
python3 x3d-bridge/tools/inline.py x3d-bridge/control-plane.html \
        x3d-bridge/out x3d-bridge/control-plane.standalone.html        # offline copy
```

`inspect` runs only the base ops and prints the bounding box, the carrier census
and **projected area on all six axis-aligned planes**. That table is how you know
which plane an area witness belongs on. Guessing it is how a cut reports
"removed 0.000 mm²" — see failure mode 3 below.

## The op vocabulary

The whole control plane is this list. Growing it is the same act as teaching the
scene a new verb; `mlab-unknown-op` is an error, never a silent skip.

| kind | args | what it does | witness |
|---|---|---|---|
| `l_bracket` | `arm wall thick width` | monolithic L profile, extruded in XZ | face census |
| `channel` | `length height wall depth` | monolithic U profile | face census |
| `plate` / `box` | `min(3) max(3)` | axis-aligned block | bbox |
| `pin` / `boss` | `cx cy r h [sink z]` | unioned pad, stood on material, sunk so no faces are coplanar | **1 shell AND a full crown: area = πr²** |
| `through_hole` | `cx cy r [z0 z1 division]` | z-axis cut, span found from the material | **area = πr²** |
| `hole_along` | `origin(3) axis(3) r depth` | oblique/cross hole | area = πr² when axis-aligned |
| `slot` | `cx cy length r [dir depth]` | stadium cut | **area = rect + πr²** |
| `chamfer` | `nose(3) u_in(3) v_in(3) leg length` | 45° tool-solid cut (no fillet panic) | face census |
| `gusset` | `x y lx ly depth` | triangular rib, unioned | 1 shell |
| `union` | `min(3) max(3)` | block union | 1 shell |
| `transform` | `translate(3)` | rigid, exact, no re-tessellation | bbox |

## The measurement doctrine (inherited, and why)

`monstertruck-lab` README §10 established that **volume from a boolean's
tessellation cannot be trusted**: the mesh is per-face-use and only `Closed`,
not `Oriented`, so the divergence theorem adds and subtracts at random. Three
independent witnesses gave three different wrong answers for the same part.

**Projected area on a plane needs no orientation** and is exact:

```
Ø4 floor hole, plane z = 0     removed 12.5661  vs  π r² = 12.5664   (−0.002 %)
Ø3.2 cross hole, plane x = 0   removed  8.0424  vs  π r² =  8.0425   (−0.001 %)
```

So every subtractive op declares *which plane it opens onto* and *what closed form
it must lose*. A cut that lands outside its tolerance is a **C-graded fail** —
visible, quantified, never absorbed into a green summary. This is the Loom's
grading discipline turned on a CAD kernel instead of a scene.

## The gate, and the controls that prove it can fail

A run ends with a verdict, not a vibe. `x3d-bridge run` exits **0** only if every
required witness is `C` / `executed` / `pass`:

```
required:     carrier-audit · topology-gate · xml-wellformed · emit-parse · control
conditional:  area-exact · boss-crown · bbox-drift   (must be green IF they ran)
```

The red tape fails it:

```
$ x3d-bridge run src/bridge.x3d out/ ; echo $?
  REFUSED WITNESS_RED: boss-crown [C fail executed]: no disk at z=11.000:
    expected pi*r^2=63.617 mm^2 of crown, measured 0.000. ...
  GATE FAILED: 1 refusal(s). The artefact was written so you can inspect it,
    but this run is NOT green.
1
```

The green tape passes it (`exit 0`, 20 C-claims, 0 refusals). And **eight
controls** run on every build, each feeding a *wrong* thing to the machinery that
must reject it — a control that is not rejected is a hole in the instrument, and
is reported as such:

| control | wrong thing | must be |
|---|---|---|
| `declared-C-refused` | `Claim::declare_pass()` | `DECLARED_NOT_MEASURED` |
| `wrong-area-rejected` | 12.9 mm² vs 12.5664 ± 0.25 | verdict false |
| `widened-tolerance-detected` | same number, 5 mm² tolerance | passes — which is *why* thresholds are written first |
| `gate-rejects-unmeasured` | a set of `L` claims | refused |
| `gate-accepts-measured` | a genuine `C` pass | accepted (a control that fails when the code is right is also a bug) |
| `unknown-op-refused` | `fillet_everything` | `UNKNOWN_OP` |
| `out-of-envelope-refused` | r = 4000 mm | `OUT_OF_ENVELOPE` |
| `under-minimum-radius-refused` | r = 0.01 mm | `OUT_OF_ENVELOPE` |

Two of these controls were **themselves wrong** on first writing — C7 used 900 mm
against a 2000 mm cap, and the gate checked only the first claim per witness name
so a red area claim passed. Both were caught by running the red tape and watching
it exit 0. A gate nobody has watched fail is not a gate.

## Grades, as used here

| grade | means | who may give it |
|---|---|---|
| **C** | a named instrument ran and showed it | `Measured::seal()` — the only constructor |
| **L** | read in code or reasoned, not run | `Claim::reasoned()` |
| **S** | suspected; model-written | `Claim::suspected()`, and every model output starts here |

`Claim::declare_pass()` exists **only to be refused** (`DECLARED_NOT_MEASURED`).
`LoomBlock::accept(&["area-exact", …])` mirrors loomkit's acceptance: a closed
set of current, C-graded, executed, passing witnesses — not a score.

## Numbered failure modes this bridge has already paid for

Each one is encoded in code, not in a comment. That is the point. Every entry was
paid for on 2026-12-11 with monstertruck 0.4.3, and every number below is a
measured reading, not an estimate.

### 1. A tool that spans open air removes nothing and says `Ok`
A `through_hole` defaulted to the part's z-extent (`0..50`) at a point where
material only reaches `z = 6`. The cylinder's shaft ran 44 mm through air. The
boolean returned `Ok`, the face count was unchanged, and the area witness read
**removed 0.0000 mm²**. It had carved the surface of empty space.
→ `material_spans()` marches the tessellation along the axis and returns the runs
that are actually material. `through_hole` defaults to the first span, and
**refuses** when there is none.

### 2. The bounding box moves after a cut, so bbox-reasoned planes measure air
After one hole the part's bbox minimum drifted to `−0.05` (a stray tool face).
A witness plane chosen from `bbox.min` then sat 50 µm off the floor and measured
the silhouette — reporting **removed −12.49 mm²**, a *negative* removal.
→ the witness plane comes from the same `material_spans()` answer that placed the
tool, and a `bbox-drift` claim is sealed at **C** with the overshoot as its
tolerance, so the drift is reported instead of merely survived.

### 3. An exact-equality plane filter measures nothing when the face moves 1e-10
A face at `6.0000000001` is not at `6`; the filter drops all of it.
→ the area helper scans `±1e-4 … ±1e-3` and keeps the largest area, and the note
says how far the plane had to be nudged.

### 4. `Closed` is not `Oriented`, so volume from a boolean lies
Inherited from `monstertruck-lab` §10 and re-confirmed here: three independent
witnesses gave three different wrong answers for the same solid. **Projected area
needs no orientation** and is exact, which is why it is the only area witness the
bridge uses.

### 5. A union that reports success and returns two shells
The classic silent failure. `boss` accepted only `boundaries().len() == 1` — and
that caught my own design error: the first tape put the boss at exactly the
`through_hole` centre, so the pad met the plate only in a thin annulus and **all
four sink values returned two shells**. A boss belongs on material, never astride
a void.

### 6. A union that returns ONE shell with the pad silently deleted
**The worst one, because every cheap check passes.** Measured:
`or(l_bracket, pad)` returns exactly **one closed shell**, the face count goes
**up** (8 → 25), the bounding box does not notice (the wall is taller) — and the
pad's material above the arm is **gone**. It deleted the protruding cylinder and
only subdivided the arm's top face. The same pad on a plain plate unions
correctly, so this is a property of the *part*, not of the op.

→ two witnesses, both at **C**:
* acceptance now also requires the result to reach the pad crown
  (`bbox.z_max ≥ pad_top`);
* a **`boss-crown`** claim measures projected area on the pad's own top plane
  against `πr²`.

The control is the point:

| part | `boss r4.5 h5` | crown area | vs `πr² = 63.617` | verdict |
|---|---|---|---|---|
| plain plate 80×40×8 | survives | **63.515** | −0.2 % | **pass** |
| L-bracket 80×50×6 | **deleted** | **0.000** | −100 % | **fail** |

A check that cannot show the difference between those two rows is not a check.

### 7. A chamfer "nose" is the edge MIDPOINT, not its end
Passing the corner `(80,40,6)` instead of the edge midpoint `(80,20,6)` builds a
prism whose extrusion runs off the part, and the cut silently no-ops. The
primitive documents this; the tape's first version ignored it.

### 8. The stadium `slot` cannot be built on this kernel — and it is not the tolerance
Three arrangements, all failing: the tape's own stadium profile, a compound tool
(two pins + a bar, unions attempted at three tolerances), and that compound
applied as **three sequential simple cuts**. Every one returns `NotClosedShell`
or `EmptyOutputShell`. In the same wall, a **round** hole builds at tol `1e-4`.
So the defect is the stadium profile's tangent joins, not position, tolerance or
overshoot. The op stays in the tape, **red**, with its reason written next to it.

### 9. My own emitter shipped invalid XML, and my own reader blessed it
The first `out/bridge.x3d` was **not well-formed**: two `MetadataString` elements
were written without their closing `/>`, and one comment carried an em dash. The
`emit-parse` claim said the loop was closed — because **the same lenient reader
wrote and read it**. A reader tolerates exactly the mistakes its writer makes.

→ `src/wf.rs` is a strict, independent well-formedness check with **four unit
tests** and a `selftest` subcommand that runs a **control that must fail**: the
bridge feeds its reader the first broken scene it ever produced and refuses to
trust itself if the reader says `Ok`. The result is a `xml-wellformed` claim
(350 elements, C, pass) and a scene Python's `ElementTree` also accepts. Emitted
prose is folded to ASCII and the fold is declared, not hidden.

Scope, stated rather than implied: this is *well-formedness*, not X3D *validity*.
Full validity needs an X3D validator and is listed in the limitations.

### 10. A gate that only looks at the first claim of each kind
The gate iterated `required` witness *names* and checked `claims.find(...)` — the
first match. So a run with three `area-exact` claims, the third red, passed. Found
by running the deliberately-red L-bracket tape and seeing exit `0`. → every claim
carrying a required name is checked; `WITNESS_RED` was added as a distinct refusal
because "the instrument worked and found a defect" is not the same as "nothing
ran", and the message now says which.

### 11. A bridge that writes nothing back
The default failure of every X3D bridge in the reference collection (0 of 260
nodes written back by one; 67 nodes with no node test by another). →
`out/bridge.x3d` contains the tape, and the bridge **re-parses its own output**
and seals an `emit-parse` claim comparing op counts. `loop closed = true` is a
measurement, not a hope.

## What a run looks like (the shipped L-bracket tape)

```
[s1_base]    l_bracket      pass   8 faces
[s2_boss]    boss           pass   8 → 25    search (0.5, 1e-4)
[s3_hole_a]  through_hole   pass  25 → 59    removed 12.5661 vs πr²=12.5664   C pass
[s4_hole_b]  through_hole   pass  59 → 93    removed 12.5661 vs πr²=12.5664   C pass
[s5_cross]   hole_along     pass  93 → 127   removed  8.0424 vs πr²= 8.0425   C pass
[s6_chamfer] chamfer        fail 127 → 127   boolean refused
[s7_slot]    slot           fail 127 → 127   the stadium does not build (failure mode 8)
loop closed = true
```

Final numbers for the shipped run — 15 claims, **C=14, L=1, S=0**, 0 refusals:

| witness | grade | status | value | vs expected |
|---|---|---|---|---|
| `area-exact` (hole A, plane z=0) | C | pass | 12.5661 | 12.5664 (−0.002 %) |
| `area-exact` (hole B, plane z=0) | C | pass | 12.5661 | 12.5664 (−0.002 %) |
| `area-exact` (cross hole, plane x=0) | C | pass | 8.0424 | 8.0425 (−0.001 %) |
| `boss-crown` (plane z=11) | **C** | **fail** | **0.0000** | 63.6173 (−100 %) |
| `bbox-drift` (after boss) | C | pass | 0.0500 | ≤ overshoot 0.05 |
| `xml-wellformed` | C | pass | 350 elements | — |
| `emit-parse` | C | pass | 7 ops | 7 |
| `topology-gate` | C | pass | 1 | 1 |

The `boss-crown` failure is the point of the whole exercise: the shape looks
finished, the kernel said `Ok`, the shell count is 1, the face count went up —
and the pad is not there. The bridge says so, in red, on the screen and in the
scene.

And the baseline tape (`src/plate.x3d`), which should always be green:

```
[b1_plate] plate         pass   0 →  6
[b2_boss]  boss          pass   6 → 23    crown 63.515 vs 63.617   C pass
[b3_hole]  through_hole  pass  23 → 39    removed 12.5663 vs πr²  C pass
[b4_hole]  through_hole  pass  39 → 55    removed 12.5663 vs πr²  C pass
```

## The display, and what it is not

`out/bridge.x3d` is the reviewable artefact: Billboard HUD panels (provenance,
claims coloured by status, op table, legend), a deterministic turntable driven by
one `TimeSensor` (law 31: one clock, one owner), a filmstrip with one marker per
op, and the probe plane drawn where the area witness was taken. No `Script`, no
`Text` (fonts need a fetch), no external asset.

`control-plane.html` is a **fallback viewport** (law 40). It draws the same mesh
with a hand-written painter's algorithm so the UI works with no network and no
X3D browser. It says so, on the page. A review made on the fallback is not a
review of the billed experience.

## Tinkering: five things to try first

1. **Move a hole.** Change `s2_hole_a` `cx` from `22` to `30`, re-run. The area
   claim stays exact; the chamfer and slot may now interact with it.
2. **Make a cut fail on purpose.** Set `s2_hole_a` `cx` to `200`. `material_spans`
   finds nothing and the bridge refuses with a reason instead of removing 0 mm².
3. **Walk outside the envelope.** Change the division to `4`. The witness still
   measures area — a 4-gon hole is *not* πr², so the claim fails and says by how
   much. That is the tool behaving correctly.
4. **Add a verb.** Add `"fillet"` to `x3d::KNOWN_OPS` without implementing it and
   watch `mlab-unknown-op` fire; then implement it in `ops.rs::run`.
5. **Break the loop.** Delete the `<MetadataSet DEF='mlab:ops'>` root, re-run, and
   read `mlab-no-ops` + the `emit-parse` failure.
