# x3d.cad — Keystone

**X3D as the hub of a CAD · CAE · CAM · BIM digital thread.** One ISO scene graph carries the
three truths of an engineered part: *intent* (the feature tape), *exact shape* (the B-rep, bound by
STEP digest and mirrored face-for-face as `CADFace`), and *evidence* (graded claims). Every
downstream consumer (drawing, CMM, CAM, FEA, BIM) binds to faces **by query**, and the file reports
which bindings still hold.

Open `docs/index.html` (one offline file, no network). Three lenses on the same X3D hub:

| lens | for | shows |
|---|---|---|
| **SHOP** | machinists | traveler by setup, drill chart vs drill series and ISO 273, inspection plan with gauges, floating-fastener check, DFM measured on the as-built |
| **ENGINEERING** | desk engineers | thread loom, story test, winding-number realization probes, calibrated FEA + hand check, stress ancestry, evidence ledger, B-rep adjacency, X3D lint, corrected loss receipt |
| **EXECUTIVE** | supervisors → CEO | release readiness, release blockers, unit cost vs quantity, feature price tags, fragility × blast-radius risk map, portfolio |
| **FIELD GUIDE** | everyone | layer cake, 24-row rosetta across X3D/STEP/IFC/USD/glTF/OpenSCAD/monstertruck, X3D's CAD gaps + proposals, false friends, laws, 18 failure modes |

## What the instruments found (measured, monstertruck 0.4.3, this Mac)

The **L-bracket** tape (from monsterlab) reports `pass` for the boss and all three holes. The hub says:

* the kernel built the base L **inside-out**: all 127 face orientation flags point inward
  (parity repair over 17 558 shared edges, 0 conflicts);
* so every boolean ran as its **De Morgan dual**: each through-hole became a **plug** (winding number
  +1.000 at the hole centre), the cross-hole left a 1.05 mm stub, and the boss union carved a
  0.5 mm **pocket**;
* the story test explains the measured volume to **−0.020 mm³** with `dual-base-inverted`. The
  next-best story is off by 131 mm³;
* the lab's own C-grade projected-area witness **passed all three phantom holes**. The floor face
  has the hole loop either way. Lab failure mode 6 ("union deletes the pad") is this same root cause;
* downstream: datum A and datum B misbind to overshoot residue (caught and **rebound** by intent
  offset), the boss-crown load is **misbound** to the pocket floor (`CAE_TARGET_MISBOUND`, solved on the
  declared fallback), and 8 references are **phantom**. Thread index 0.22, readiness 28.

The **plate** is the control: every feature probes real, `as-reported` wins the story test
(+0.117 mm³), the thread binds 13/13, SF 4.91, readiness 98.7.

The **wall** (IFC4) shows that IFC's implicit geometry is a tape too (extrude → `IfcRelVoidsElement`
→ `IfcRelFillsElement`). It is evaluated exactly and projected into `CADLayer`/`CADAssembly`/`CADPart`/`CADFace`
with GUIDs and Psets. Net volume equals `Qto_WallBaseQuantities.NetVolume` (1.800 m³).

## Rebuild

```sh
cd engine/monstertruck-lab && cargo build --release -p x3d-bridge && cd ../..
B=engine/monstertruck-lab/target/release/x3d-bridge
for t in plate bracket; do $B run tapes/$t.x3d runs/$t; $B hub tapes/$t.x3d runs/$t; done
python3 pipeline/hub.py            # analysis + hub.x3d + part.scad + wall.ifc + docs/index.html (about 2 min)
python3 pipeline/hub.py --site     # re-inline web/ only, from the cached analysis
```

`x3d-bridge hub` is new here (`engine/monstertruck-lab/x3d-bridge/src/hub.rs`). It runs the tape op by
op, names every B-rep face by its carrier's content hash, records which op gave birth to each carrier
and which ops changed it, tessellates **per face**, writes the shared-edge adjacency, and writes `part.step`.

## Layout

```
tapes/                    the instruction tapes (X3D MetadataSet programs)
engine/monstertruck-lab/  the kernel lab + x3d-bridge (from monsterlab-full.zip) + hub.rs
runs/<part>/              bridge.x3d run.json loom.json (bridge) · faces.json part.step (hub cmd)
                          hub.x3d hub.display.x3d part.scad (pipeline) · wall/wall.ifc
pipeline/hub.py           orientation repair, mass props, story test, realization probes, face queries,
                          thread, DFM, process plan, cost, readiness, site build
pipeline/fea.py           voxel hex8 linear elasticity + cantilever calibration
pipeline/emit.py          X3D 4.0 CADInterchange hub writer + lint + OpenSCAD re-expression
pipeline/ifc_wall.py      IFC4 wall/opening/window specimen + its X3D projection
pipeline/specimens.json   human intent: material, datums, PMI, load case, shop assumptions
pipeline/crosswalk.json   the field guide's content
web/                      page source; docs/index.html is the built, self-contained page
```

## Grades and honest scope

Every claim is **C** (measured here by a named instrument), **L** (read or reasoned), or **S** (assumed).

* FEA is a voxel hex8 model (1 mm), calibrated each run against a Timoshenko cantilever
  (FE/theory 0.985). Stresses at holes are smeared over a voxel. The safety factor uses
  max(FE p99.5, beam hand-calc) and is graded **L**, not a certified analysis.
* Shop rates, MRR, setup times and CO₂ factors are **S** inputs in `specimens.json`. Edit them to your floor.
* `hub.x3d` passes the hub's own structural lint (well-formed, node vocabulary, one Shape per CADFace,
  metadata containerFields, DEF/USE, index ranges, UNIT). **No XSD/Schematron validator was run.**
* `wall.ifc` is hand-written IFC4. **No IFC reader was run on it.** Open it in Bonsai or BIMvision to check.
* `part.scad` is **emitted, not evaluated**: OpenSCAD is not installed here.
* The kernel is monstertruck 0.4.3. The findings are about this kernel and these tapes.
