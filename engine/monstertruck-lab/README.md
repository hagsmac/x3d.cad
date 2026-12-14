# monstertruck-lab

A hacker's workbench for the **monstertruck** B-rep CAD kernel (Rust).
Not a tutorial that draws a cube. A *lab*: measured behaviour, failure modes,
and the helper functions that make a real part come out the other end.

```
cargo run --release --example bracket_lab          # the whole pipeline
cargo run --release --example stability_map        # the boolean stability map
cargo run --release --example fillet_probe         # where the fillet dies
cargo run --release --example jitter_probe         # how stochastic a boolean is
python3 tools/render.py out/bracket.obj out/bracket.html   # orbit the result
```

**Status of the shipped part** (verified, not asserted): two Ø4 floor holes, one
Ø3.2 cross-hole and one Ø9 boss all build; every opening is the exact analytic
size to 0.0 % error; the solid is one closed, connected, manifold shell. The 12 mm
slot is the one feature this kernel version will not build — see §13.

Everything below is **measured on this machine**, monstertruck `0.4.3`,
rustc 1.100, x86_64 Linux, release builds. Numbers reproduce with the examples
named in each section. Where I say "always/never", I mean "in every configuration
I tried", and the probe that tried it is in `examples/`.

---

### `examples/union_witness.rs` — the union that deletes your boss

```sh
cargo run --release --example union_witness
```

```
plate 80x40x8 + pad      shells 1  faces 23  crown  63.515 / 63.617  pad survived
L-bracket     + pad      shells 1  faces 25  crown   0.000 / 63.617  PAD DELETED
```

Both are `Ok`. Both are one closed shell. Both have **more** faces than they
started with. The kernel never says a word. Only projected area on the pad's own
top plane tells them apart. This is the finding that became `x3d-bridge`'s
`boss-crown` witness, and it is the reason that bridge gates on measurements
rather than on the kernel's return value.

## The X3D control plane (a second deliverable, same kernel)

`x3d-bridge/` puts **X3D in front of this kernel as a control plane**: a scene
file holds an instruction tape, the bridge executes it on monstertruck, and the
kernel writes a self-evidencing scene back. It carries this lab's measurement
doctrine forward (projected area, never volume from a boolean) and adds three
witnesses this lab did not have: `boss-crown`, `xml-wellformed`, and
`emit-parse`. Start at [`x3d-bridge/README.md`](x3d-bridge/README.md); the
headline finding is failure mode 6, a union that returns one closed shell with
the pad silently deleted, caught only by measuring the pad's own top plane.

## 0. The mental model

A B-rep solid is not a mesh:

```
Solid ── Vec<Shell>        outer boundary + optional void shells
  Shell ── Vec<Face>       one untrimmed surface + trimmed wires
    Face ── Wire           outer loop + inner loops (holes)
      Wire ── [Edge]       ordered, oriented, back-of-i == front-of-i+1
        Edge ── Vertex, Vertex, Curve    the exact analytic carrier
```

`triangulation(tol)` leaves this world. Every question — "is it watertight?",
"why did my boolean fail?", "why is the STEP file 3 MB?" — is answered by knowing
which side of that line you are on.

---

## 1. Law: one edge per *face-use*

`shell.edge_iter()` on a **cube** yields **24** edges, not 12. The B-rep stores
the edge once in each adjacent face, with opposite orientation. A deduplicated
census (`diag::census`) is the only one that matches your intuition:

```
cube:   F=6  E=12 (uses 24)  V=8   χ=2   genus=0
```

**Consequence.** `fillet_edges(shell, &all_24_edges, …)` **panics** with
`index out of bounds` inside `monstertruck-fillet` (`topology.rs:237`). The
kernel never returns an error — it aborts the process.

* Fix: `geom::dedupe_edges()` before you feed any edge list to the fillet or to
  your own adjacency logic (`geom::edge_key` is a quantised geometric key,
  independent of which face owns the copy).
* Contain it anyway: `robust::contain("fillet", …)` turns the panic into `None`.
  Repro: `examples/fillet_probe.rs`.

Deduping does not make a 12-edge cube fillet succeed — see §5.

---

## 2. Law: `tol` is a **window**, not a precision

`solid::and(a, b, tol)` / `solid::or(a, b, tol)`: `tol` is the distance below
which two points are considered the same point. It is not "accuracy". It has a
**usable band**, and outside the band you get either an error or — worse —
silence.

Measured window for a Ø4 hole in a 6 mm plate (`examples/stability_map.rs`):

```
tol        1e-4   2e-4   5e-4   1e-3   2e-3   5e-3   1e-2   3e-2   1e-1
ov=0.05      +      +      +      +      +      .      .      .      .
```

Below ~1e-4 the SSI marcher cannot weld its own seam vertices; above ~2e-3 it
starts fusing points that should stay distinct. The window is about **one decade
wide**, and it **moves with feature size** — a 500 mm part needs a wider band, a
0.5 mm feature needs a tighter one.

So: never hard-code a tolerance. Sweep it (`robust::ladder`) and log the trace.

---

## 3. Law: `Ok(solid)` does not mean success

Three distinct failure modes, all observed:

| what you get | meaning |
|---|---|
| `Err(InvalidOutputShell { source: NotClosedShell })` | honest failure |
| `Ok(s)` with `s.boundaries().is_empty()` | **silent** failure — zero shells, no error |
| `Ok(s)` with `s.boundaries().len() == 2` after a union | silent partial failure — your pad became a floating shell |

Measured: a through-hole cut at `overshoot = 0, tol ≥ 1e-2` returns
`Ok` and **empty** for every tolerance rung. If you then write
`s.boundaries()[0]`, you panic in *your* code and blame the kernel.

**Rule:** every boolean result goes through a gate *and* an acceptance predicate:

```rust
robust::cut_retrying_where(&part, |over| build_tool(over), &OVERSHOOTS, &RUNGS,
    |s| s.boundaries().len() == 1 && s.boundaries()[0].len() > before);
```

`cut_retrying`/`join_retrying` (and their `_where` variants) search **two axes**
— overshoot × tolerance — because the success region is a 2-D patch, not a
1-D one.

---

## 4. Law: coplanar faces are poison; overshoot everything

The single most valuable knob in this repo is `OVERSHOOT`.

```
A. through-hole, overshoot sweep (rows) × tol (cols)
   ov=0.00    .   .   .   .   .   .   0   0   0      <- ALWAYS dead
   ov=0.01    .   +   +   +   .   .   .   .   .
   ov=0.05    +   +   +   +   +   .   .   .   .      <- the sweet spot
   ov=0.20    .   .   .   .   .   .   .   .   0      <- too much, dies again
   ov=1.00    .   .   .   .   .   .   .   .   .
```

* **`overshoot = 0` is always dead.** A tool face that terminates exactly on a
  target face produces a degenerate (zero-length) intersection curve, and the
  marcher cannot classify it. This applies to *every* face of *every* tool.
* **Bigger is not monotonically better.** Past ~0.2 mm on this part the tool's
  own seams create near-tangential intersections and it fails again.
* **The minimum viable overshoot is geometry-dependent.** The same plate took
  0.05 mm for a Ø4 hole, but **0.5 mm** for a Ø3.2 cross-hole and a 12 mm slot
  (`examples/order_probe.rs`). Rule of thumb: start at 1 % of the smallest
  bounding dimension, and if it fails, ×10 before touching anything else.
* **Unions have the same rule, inverted.** `sink = 0` (pad sitting exactly on the
  floor) never works; `sink = 0.1` works at every tolerance tested. Overlap, never
  abut.

---

## 5. The corner problem: you cannot fillet a cube's 12 edges

```
single edge          OK  -> 7 faces
4 parallel edges     OK  -> 10 faces  (r = 0.1 and 0.3 both fine)
4 coplanar edges     OK  -> 10 faces
all 12 edges         PANIC (index out of bounds)
8 edges, two sets    OK  -> 14 faces
```

Rolling-ball fillets work on **isolated edges and simple chains**. The instant a
second fillet has to blend into a corner where another fillet already lives, the
algorithm has no corner patch and walks off the end of an array. There is no
`Result` — it panics.

Practical consequences:

1. Fillet **before** booleans and **one chain at a time**; re-collect edges from
   the mutated shell between calls.
2. For corners, **use a chamfer tool solid** instead. A 45° prism subtracted from
   the corner is boring, robust, and manufacturable: `parts::edge_chamfer`.
3. `parts::rounded_rect(w, h, r, n)` gives you a rounded corner *in a planar
   profile*, i.e. for free at extrusion time. This is almost always what you
   actually wanted.
4. Check `FilletError::DegenerateEdge` yourself: the kernel rejects edges shorter
   than `2·radius`, and it does this *before* doing work.

---

## 6. `is_geometric_consistent()` is FALSE after every boolean

A plate cut by a cylinder returns: `Closed`, connected, 42 faces,
`is_geometric_consistent() == false`.

That is not a bug — boolean output contains `IntersectionCurve`s that are solved
numerically, so the edge↔carrier round-trip is accurate to `tol`, not to
`TOLERANCE` (1e-6). If you gate on geometric consistency after a boolean you
reject **every working part you will ever build**.

Split validation in two (`robust::gate_topology` / `robust::gate_geometry`):

| gate | what it checks | when |
|---|---|---|
| topology | non-empty, `Closed`/`Oriented`, connected | always, including after booleans |
| geometry | carriers agree with topology to 1e-6 | only on geometry *you authored* (profiles, extrusions, imported STEP) |

And validate boolean output *empirically* instead — but with the right ruler:
projected area on a plane (`diag::projected_area`), not volume. See §10; I got
this wrong three times before the numbers lined up.

`ShellCondition::Closed` (watertight, orientation unproven) is perfectly usable;
only `Oriented` gives you guaranteed outward winding for STL.

---

## 7. Booleans are not stochastic — they are *threshold-sensitive*

I expected noise. There isn't any. Jitter the tool placement by `amp` mm and
re-run the identical intent 24 times at `overshoot = 0.05, tol = 1e-3`
(`examples/jitter_probe.rs`):

```
 amp(mm)     ok   empty    err   ok-rate
   0e0       24       0      0     100 %
   1e-9      24       0      0     100 %
   1e-6      24       0      0     100 %
   1e-4      24       0      0     100 %
   1e-3      24       0      0     100 %
   1e-2      24       0      0     100 %
```

Completely robust once `(overshoot, tol)` is in the good band. The same geometry
with the *same* jitter at a bad tolerance fails 100 % of the time. So the
behaviour is:

* **deterministic** for fixed input;
* **insensitive** to placement noise, given a usable `(overshoot, tol)`;
* **catastrophically discontinuous** in `(overshoot, tol)` and in feature size.

That is a much better failure mode than randomness — it means the bug is always
*yours to find*, and it is always in one of three places: a coplanar face, a
tolerance outside the window, or a feature too small for the marcher to resolve.

Where it *is* sharp: an exact-geometry tolerance sweep off the end of the band
does not degrade gently —

```
tol=1e-4 .. 2e-3  -> ok
tol=5e-3          -> err  InvalidOutputShell
tol=1e-2          -> Ok, but EMPTY   (silent)
```

Two adjacent rungs, one honest error and one lie. Which is why you always walk a
ladder and always check for emptiness.

---

## 8. Order matters, and nobody will tell you

Same three features, same tolerances, different order:

```
hole A -> hole B -> cross-hole      : all three OK
cross-hole first (at overshoot 0.05): FAIL at every tolerance
cross-hole first (at overshoot 0.5) : OK, 25 faces
```

The cross-hole was the *hardest* feature in the part: on its own it needed 0.5 mm
of overshoot (10× what a floor hole needed), because its tool's axis lies exactly
in the plate's mid-thickness plane and one of its faces ends up nearly coplanar
with the plate's top face. Once two floor holes had subdivided the geometry, the
same cut went through at 0.05 mm in the full pipeline.

So "it works" is a property of `(feature, current topology, overshoot, tol)`, not
of the feature alone. If a cut refuses, try it **later** in the sequence before
you change its dimensions.

**Practical staging order that works** (and why):

1. **Profile extrusion** — one clean solid, no boolean, exact carriers.
2. **Chamfers/ribs as tool solids** — while the topology is simple.
3. **Big subtractive features** (through-holes) — biggest cuts first.
4. **Small features** — smallest last, on the most subdivided topology.
5. **Unions** — last, and always with a sink.

If a step refuses: reorder it. Bisect with `Config` toggles
(`no_boss`, `no_slot`, …) rather than guessing.

---

## 9. Arc division is not tessellation density

`primitive::circle(start, origin, axis, division)` with `division = 16` builds
**16 exact arc edges** — 16 pieces of analytic geometry the boolean must
intersect. It is not "how round it looks" (that is `triangulation(tol)`).

Measured, division 8 vs 16 vs 32 for a hole cut: the stable band is essentially
identical, but B-rep face count and boolean cost scale linearly.

* Keep `division` at **8–16** for CSG.
* Raise it (32–64) **only** for the final export if you need a smooth cylinder
  without tessellation error — and expect every boolean to get slower and more
  fragile.

---

## 10. Measurement lies — all three of my volume witnesses were wrong

This is the section I would have wanted before I started. The kernel was right
the whole time; **my measuring code was wrong three times over**, and each wrong
answer pointed at a different innocent suspect.

The test: an L-bracket (exact volume 29 760 mm³, exact top face 2 960 mm²) with a
Ø4 through-hole, whose opening area must be exactly `π r² = 12.566 mm²`.

| witness | what it said | why it lied |
|---|---|---|
| signed-tetrahedron volume on the tessellation | **+1.24 mm³** (material *added*) | the soup is per-face (one vertex per face-use) and only `Closed`, not `Oriented` — signed contributions cancel at random |
| the same, after propagating consistent orientation over the welded mesh | +1.24 mm³ | welding fixes connectivity but the winding is still not globally outward, and the flip heuristic picks the wrong sign |
| a from-scratch STEP parser (third opinion, `tools/step_volume.py`) | 0.592 vs 0.820 expected on the kernel's own doctest | my loop integrator was wrong in a different way |
| **projected area at a plane** (`diag::projected_area`) | **removed 12.57 mm², expected 12.57 mm²** | it can't lie: it needs no winding and no connectivity |

The trustworthy primitive:

```
L-bracket, 21-step probe, tess tol 0.02:
  stock                                     top face 2960.00 mm²
  after Ø4 hole, div=16, overshoot 0.05     top face 2947.43 mm²   (-12.57)
  after Ø4 hole, div=8,  overshoot 0.50     top face 2947.43 mm²   (-12.57)
```

`π r² = 12.566`. It lands to the last digit, at every tolerance and division. The
holes are real, correctly sized, and correctly placed. The booleans work.

**What to take away**

1. **Measure projected area on a plane** (`diag::projected_area`) when you need a
   truth you can compute analytically. Pick a face your feature opens onto and
   compare against `π r²`, `w·h`, etc.
2. **Do not trust volume** from a tessellation of boolean output. If you must,
   report it as approximate and say which method produced it.
3. **`Closed` ≠ `Oriented`.** A `Closed` shell is watertight but its face
   orientation was never proven. That is enough to slice, mesh and measure area;
   it is *not* enough for the divergence theorem or for STL winding.
4. **Always audit the carriers too** (`diag::audit_carriers`). `plane=10 →
   nurbs=32` after a cut tells you curved geometry appeared; combined with a
   projected-area check it pins down both "did it happen" and "is it the right
   size".

### Tessellation convergence (still useful, just not for truth)

```
   tol        volume       area      tris
  5.0e-1    29731.812   11902.911    35950
  1.0e-1    29731.812   11902.911    35950     <- identical: the tessellator
  5.0e-2    29731.527   11904.052    56274        floors out on parameter-space
  1.0e-2    29731.504   11905.164    60626        subdivision before tol does
```

Two readings: convergence is **from below** for convex carriers (chords cut
inside), and **tolerance stops mattering** once it is small relative to the
surface's curvature scale. Chasing `tol` below that point costs 10× triangles for
0 accuracy — the identical rows at 0.5 and 0.1 are not a typo.

Watertightness of the soup needs **welding first**: the tessellator emits one
position per face-use (56 450 verts for 56 274 triangles), so indices carry no
connectivity. `diag::measure` welds on a `tol`-scaled grid and then requires every
directed half-edge to have exactly one opposite twin.

---

## 11. Export: three formats, three lies

| format | keeps | loses |
|---|---|---|
| STEP AP214 | exact analytic/NURBS surfaces, topology, units | nothing geometric — **the only lossless one** |
| OBJ | triangles, groups | every curve and every analytic surface |
| STL | triangles | topology (soup with duplicated vertices) |

* STEP is your source of truth (`io::write_step`). 3.7 MB for a 127-face part is
  normal — it is writing analytic surfaces, not triangles.
* The kernel writes STEP from a **compressed** solid: call `solid.compress()`
  first (`io::write_step` does).
* Check for `MANIFOLD_SOLID_BREP` in the output. Its absence means the writer
  emitted shell topology instead of a solid brep — usually because the solid has
  more than one boundary shell.
* **Never re-import an STL and expect to fillet it.** You will be filleting a
  triangulation and the kernel will spend its whole tolerance budget recovering
  what it lost.

`tools/render.py` turns any OBJ into one self-contained HTML file with orbit/zoom
and flat shading — no wgpu, no network, no build step. Painter's algorithm is
deliberately dumb: it is correct for convex parts and instructive (wrong) for
concave ones.

---

## 12. The helper API this lab gives you

```rust
// geometry
geom::Frame::new(origin, normal)     // a plane frame; .lift(x,y), .spin(rad)
geom::xz() / geom::xy()              // section-plane frames
geom::extrude_polygon(&frame, &pts, h)    // profile → solid, winding normalised
geom::extrude_profile(&frame, &loops, h)  // several loops = holes
geom::ngon(n, r, rot) · geom::rounded_rect(w,h,r,n) · geom::ribbon(path,w)
geom::edge_key(&e) · geom::dedupe_edges(&edges)
geom::edges_parallel_to(&shell, dir, cos_tol)  // "the four vertical edges"
geom::edges_on_plane(&shell, origin, n)

// parts and tools (all tools come back inverted, ready to subtract)
parts::l_bracket(arm, wall, thick, width)      // ONE profile, no union
parts::channel(length, height, wall, depth)
parts::pin_z(cx, cy, r, z0, z1, div)
parts::through_hole_over(cx, cy, r, z0, z1, div, overshoot)
parts::hole_along_over(origin, axis, r, depth, div, overshoot)
parts::slot_over(center, axis, dir2d, length, r, depth, overshoot)
parts::edge_chamfer(nose, u_in, v_in, leg, length, overshoot)  // corners!
parts::gusset(x, y, lx, ly, depth)

// robustness
robust::attempt(op, a, b, tol)                // one shot + timing + validation
robust::ladder(op, a, b, &rungs)              // 1-D sweep + full trace
robust::cut_retrying_where(&part, build, &overshoots, &rungs, accept)
robust::join_retrying_where(...)              // same, for unions
robust::gate_topology / gate_geometry / diagnose
robust::contain(label, || ...)                // panic → None
robust::fingerprint(label, &trace)            // "✓ ✓ · · · ·"

// diagnostics
diag::census(&shell) · diag::topological_report(&solid)
diag::audit_carriers(&solid)                  // faces per analytic carrier type
diag::projected_area(&solid, axis, coord, tol)// THE trustworthy measurement
diag::measure(&solid, tol)                    // area, tris, half-edges (volume: see §10)
diag::volume_by_rays(&solid, tol, grid)       // orientation-independent, coarse
diag::ngon_prism_volume(r, n, h)              // analytic expectation
diag::VolumeCheck::new(...)                   // expected vs measured, with verdict
diag::print_convergence(label, &solid, &tols)

// io
io::write_step / write_obj / write_stl / write_svg_projection

// third-party witnesses (python, no shared code with the kernel)
tools/render.py out/bracket.obj out/bracket.html   // interactive orbit viewer
tools/step_volume.py out/bracket.step              // parse the STEP text directly
```

---

## 13. Tinkering checklist

When something does not build, in this order:

1. **Gate the input.** `robust::diagnose(&part)` — is the thing you are cutting
   already a closed, connected solid?
2. **Is any tool face coplanar with a part face?** Then `overshoot` is 0 on that
   axis. Fix the tool, not the tolerance.
3. **Sweep overshoot × tolerance** (`stability_map.rs` prints the map). Do not
   tune one number at a time.
4. **Check for `Ok`-but-empty.** `s.boundaries().is_empty()` — the kernel will
   hand you a zero-shell solid with no error.
5. **Reorder the features.** Big cuts before small ones; unions last.
6. **Lower `division`.** 16 → 8 has rescued more booleans than any other single
   change.
7. **Replace the boolean with a profile.** If two features share a plane, model
   the cross-section and extrude once. The fastest boolean is the one you never
   run.
8. **Accept less.** A through-slot with two near-tangent arc joins may simply be
   outside this kernel's envelope today. Model it as two overlapping holes plus a
   rectangular pocket, or as a profile with a hole loop.

---

## 14. What is genuinely nice about this kernel

* **The builder is honest and low-level.** `vertex → edge → wire → face → solid`
  through `extrude`/`revolve` means you can *see* the topology you are making.
  `primitive::cuboid`, `primitive::circle`, `profile::solid_from_planar_profile`
  cover the parts you actually build.
* **`profile::attach_plane_normalized`** classifies loops as outer/hole, fixes
  winding, and rejects ambiguous nesting with a typed error. Getting hole winding
  right by hand is the classic B-rep footgun and this kills it.
* **Transforms are exact and cheap** (`builder::translated/rotated/scaled` are
  `Mapped<Matrix4>`).
* **Typed errors, not `None`.** `ShapeOpsError` tells you *which* shell, *which*
  phase (`DivideFacesFailed`, `UnknownClassificationFailed`,
  `AltShellConversionFailed`, `InvalidOutputShellCondition`) — that is more
  diagnostic surface than most kernels expose.
* **STEP out of the box**, with analytic surfaces preserved.
* **The traits are generic over curve/surface type**, so you can swap a
  `NurbsSurface` for your own carrier and the boolean/fillet passes still compile.

## 15. What will bite you (summary)

| trap | cost |
|---|---|
| `boundaries()[0]` on boolean output | panic on empty solids |
| gating on `is_geometric_consistent()` | rejects every good boolean result |
| `overshoot = 0` anywhere | silent no-op or error, always |
| filleting all edges at once | process abort, no `Result` |
| assuming `tol` is precision | works at 1e-3, silently empty at 1e-2 |
| reusing a `Shell` after mutation | stale edges; re-collect between fillets |
| `division = 64` "for quality" | slower, more fragile booleans |
| trusting `χ = 2` after vertex dedupe | pinched vertices hide inside it; check `singular_V` |
| trusting volume from a boolean's tessellation | measured **+1.24 mm³ for a 73 mm³ hole**; use projected area |
| assuming `Closed` means correctly oriented | it does not; divergence theorem and STL winding will be wrong |

---

*Built against `monstertruck 0.4.3` (features: modeling, meshing, solid, step).
The kernel is young and moves fast — re-run the probes before trusting these
numbers on a new version. That is what the probes are for.*
