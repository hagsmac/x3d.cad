"""Emit the hub: one X3D 4.0 CADInterchange file per specimen, plus a .scad second producer.

Layout of hub.x3d (the order is the argument):

  head        UNIT statements (length mm, mass g, force N): the bridge's loss receipt
              said "X3D has no unit field"; X3D has had UNIT since 3.3, so units go
              from lost/L to kept/C here.
  WorldInfo   metadata = x3dcad:hub, the digital thread as typed MetadataSets:
                intent     the instruction tape, verbatim (it is executable)
                exact      the STEP AP214 file by sha256 + carrier census
                material   density, E, nu, yield (graded L: handbook)
                mass       volume, area, mass, COM, inertia tensor (C)
                datums     A|B|C bound to persistent face names
                pmi        semantic GD&T, each bound to faces (X3D has no PMI node)
                cae        load case by face query, calibration, results, refusals
                cam        setups, drill chart, cycle time, cost curve (S)
                thread     every downstream reference and whether it still binds
                evidence   every claim with grade and instrument
  CADLayer > CADAssembly > CADPart(rotation Z-up -> Y-up) > CADFace x N
              one CADFace per exact B-rep face; its metadata names the carrier,
              the op that gave birth to it, the ops that changed it, its stress.
  Viewpoints  iso / top / front, plus one per bore for the machinist.
"""
import json
import math
import xml.etree.ElementTree as ET
from pathlib import Path

PALETTE = ["#9aa6b2", "#e0a458", "#4fb3bf", "#c96bcb", "#7bc96f", "#e06c75", "#d4c15a", "#6f8be0"]


def esc(s):
    return (str(s).replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;").replace("'", "&apos;").replace('"', "&quot;"))


def mfstr(vals):
    return " ".join('"' + str(v).replace("\\", "\\\\").replace('"', '\\"') + '"' for v in vals)


def num(x, nd=6):
    if x is None:
        return "0"
    r = round(float(x), nd)
    return "0" if r == 0 else (str(int(r)) if r == int(r) and abs(r) < 1e12 else repr(r))


class W:
    def __init__(self):
        self.lines = []
        self.d = 0

    def open(self, tag, **a):
        self.lines.append("  " * self.d + f"<{tag}{self.attrs(a)}>")
        self.d += 1

    def close(self, tag):
        self.d -= 1
        self.lines.append("  " * self.d + f"</{tag}>")

    def leaf(self, tag, **a):
        self.lines.append("  " * self.d + f"<{tag}{self.attrs(a)}/>")

    def raw(self, s):
        self.lines.append(s)

    def comment(self, s):
        self.lines.append("  " * self.d + "<!-- " + s.replace("--", "- -") + " -->")

    @staticmethod
    def attrs(a):
        out = []
        for k, v in a.items():
            if v is None:
                continue
            k = {"cf": "containerField", "DEF_": "DEF", "USE_": "USE", "class_": "class"}.get(k, k)
            out.append(f" {k}='{esc(v)}'")
        return "".join(out)


def md(w, name, value, cf="value"):
    """One typed metadata leaf; the type follows the Python value."""
    if isinstance(value, bool):
        w.leaf("MetadataBoolean", name=name, value="true" if value else "false", cf=cf)
    elif isinstance(value, int):
        w.leaf("MetadataInteger", name=name, value=str(value), cf=cf)
    elif isinstance(value, float):
        w.leaf("MetadataDouble", name=name, value=num(value, 9), cf=cf)
    elif isinstance(value, (list, tuple)) and value and all(isinstance(v, (int, float)) and not isinstance(v, bool) for v in value):
        w.leaf("MetadataDouble", name=name, value=" ".join(num(v, 9) for v in value), cf=cf)
    elif isinstance(value, (list, tuple)):
        w.leaf("MetadataString", name=name, value=mfstr(value), cf=cf)
    elif value is None:
        w.leaf("MetadataString", name=name, value='"null"', cf=cf)
    else:
        w.leaf("MetadataString", name=name, value=mfstr([value]), cf=cf)


def mset(w, name, items, cf="value", ref=None):
    w.open("MetadataSet", name=name, cf=cf, reference=ref)
    for k, v in items:
        if isinstance(v, dict):
            mset(w, k, list(v.items()))
        else:
            md(w, k, v)
    w.close("MetadataSet")


def hexrgb(h):
    return " ".join(num(int(h[i:i + 2], 16) / 255, 3) for i in (1, 3, 5))


def write(A, out_dir, elide=False):
    out_dir = Path(out_dir)
    w = W()
    w.raw("<?xml version='1.0' encoding='UTF-8'?>")
    w.raw("<!DOCTYPE X3D PUBLIC 'ISO//Web3D//DTD X3D 4.0//EN' 'https://www.web3d.org/specifications/x3d-4.0.dtd'>")
    w.open("X3D", profile="CADInterchange", version="4.0",
           **{"xmlns:xsd": "http://www.w3.org/2001/XMLSchema-instance",
              "xsd:noNamespaceSchemaLocation": "https://www.web3d.org/specifications/x3d-4.0.xsd"})
    w.open("head")
    w.leaf("component", name="CADGeometry", level="2")
    w.leaf("unit", category="length", name="millimetre", conversionFactor="0.001")
    w.leaf("unit", category="mass", name="gram", conversionFactor="0.001")
    w.leaf("unit", category="force", name="newton", conversionFactor="1")
    for k, v in [("title", f"x3d.cad hub - {A['title']}"), ("description", "X3D as the hub of a CAD/CAE digital thread: intent, exact geometry, product structure, PMI, simulation, manufacturing and evidence in one ISO scene graph."),
                 ("generator", "x3d.cad hub.py + x3d-bridge (monstertruck 0.4.3)"), ("x3dcad:schema", "x3d.cad.hub/1"),
                 ("x3dcad:tape-sha256", A["tape_sha256"]), ("x3dcad:step-sha256", A["step_sha256"]),
                 ("x3dcad:axis-policy", "source Z-up, runtime Y-up via CADPart rotation; geometry left in source frame"),
                 ("x3dcad:grades", "C measured here by a named instrument / L read or reasoned / S assumption"),
                 ("license", "derived artefact; monstertruck is Apache-2.0")]:
        w.leaf("meta", name=k, content=v)
    w.close("head")
    w.open("Scene")

    # ------------------------------------------------------------------ the thread
    w.open("WorldInfo", title=A["title"], info=mfstr([A["role"], "Open the x3dcad:hub MetadataSet: it is the product record."]))
    w.open("MetadataSet", DEF_="x3dcad_hub", name="x3dcad:hub", cf="metadata", reference="https://github.com/hagsmac/x3d.cad")

    w.comment("INTENT: the executable instruction tape, verbatim. x3d-bridge runs this.")
    w.open("MetadataSet", name="intent", cf="value")
    md(w, "tape-sha256", A["tape_sha256"])
    troot = ET.fromstring(A["tape_xml"])
    fixed = 0
    for parent in troot.iter("MetadataSet"):
        for ch in parent:
            if ch.tag.startswith("Metadata") and ch.get("containerField") != "value":
                ch.set("containerField", "value")
                fixed += 1
    if troot.get("DEF") == "mlab:ops":
        troot.set("DEF", "mlab_ops")  # ':' is not legal in an XML ID; DEF is xs:ID
    A["tape_normalized"] = fixed
    md(w, "normalized", f"{fixed} Metadata children given containerField='value' (the source tape left them on the default 'metadata', which in strict X3D is a single SFNode slot); DEF mlab:ops -> mlab_ops (':' is illegal in xs:ID)")
    w.raw("  " * w.d + ET.tostring(troot, encoding="unicode").strip())
    w.close("MetadataSet")

    w.comment("EXACT: the B-rep lives in STEP; X3D binds to it by digest and mirrors its face census.")
    census = {}
    for f in A["faces"]:
        census[f["kind"]] = census.get(f["kind"], 0) + 1
    mset(w, "exact", [("format", "ISO 10303-21 AP214 (monstertruck writer)"), ("url", "part.step"), ("sha256", A["step_sha256"]),
                      ("bytes", A["step_bytes"]), ("faces", len(A["faces"])), ("edges", A["edges"]),
                      ("census", {k: v for k, v in sorted(census.items())}),
                      ("euler", f"F={len(A['faces'])} E={A['edges']}"),
                      ("grade", "C: sha256 computed over the file this hub was built beside")])

    mset(w, "material", [(k, v) for k, v in A["material"].items()])
    m = A["mass"]
    mset(w, "mass", [("volume-mm3", m["volume"]), ("area-mm2", m["area"]), ("mass-g", m["mass_g"]), ("com-mm", m["com"]),
                     ("inertia-g-mm2", [x for row in m["inertia"] for x in row]), ("principal-g-mm2", m["principal"]),
                     ("frame", "about the centre of mass, source axes (Z-up), millimetres"),
                     ("method", "divergence theorem over per-face oriented triangles"),
                     ("intent-volume-mm3", A["v_intent"]), ("reported-ops-volume-mm3", A["v_reported"]),
                     ("deficit-mm3", A["deficit"]), ("deficit-explained-by", A["culprit"] or "nothing (no deficit)")])

    w.open("MetadataSet", name="datums", cf="value")
    for k, d in A["datums"].items():
        mset(w, k, [("label", d["label"]), ("status", d["status"]), ("faces", [A["faces"][i]["name"] for i in d["faces"]])])
    w.close("MetadataSet")

    w.comment("PMI: semantic GD&T. X3D 4.0 has no PMI node; this is the proposed x3dcad:pmi convention.")
    w.open("MetadataSet", name="pmi", cf="value", reference="ASME Y14.5-2018 / ISO 1101 / STEP AP242 semantic PMI")
    for p in A["pmi"]:
        items = [("text", p["text"]), ("type", p["type"]), ("feature", p["feature"]), ("status", p["status"]),
                 ("faces", [A["faces"][i]["name"] for i in p["faces"]])]
        for k in ("nominal", "plus", "minus", "tol", "datums", "measured"):
            if p.get(k) is not None:
                items.append((k, p[k]))
        mset(w, p["id"], items)
    w.close("MetadataSet")

    c = A["cae"]
    w.open("MetadataSet", name="cae", cf="value", reference="voxel hex8 linear elasticity (pipeline/fea.py)")
    lc = c["loadcase"]
    mset(w, "loadcase", [("id", lc["id"]), ("name", lc["name"]), ("force-N", float(lc["force_N"])), ("direction", lc["direction"]),
                         ("support-query", json.dumps(lc["fixed"])), ("load-query", json.dumps(lc["load"])), ("load-used", c["used_load"]),
                         ("refusal", c["refusal"]["code"] if c["refusal"] else "none")])
    cal = c["calibration"]
    mset(w, "calibration", [("case", f"cantilever {cal['L']}x{cal['b']}x{cal['t']} mm, P {cal['P']} N"), ("tip-fe-mm", cal["tip_fe"]),
                            ("tip-timoshenko-mm", cal["tip_timo"]), ("ratio", cal["ratio"])])
    mset(w, "results", [("elements", c["n_el"]), ("dof", c["n_dof"]), ("vonmises-max-MPa", c["vm_max"]), ("vonmises-p99.5-MPa", c["vm_p995"]),
                        ("displacement-max-mm", c["u_max"]), ("safety-factor", c["sf"]), ("reaction-z-N", c["reaction"]),
                        ("stress-ancestry", [f"{a['op']}:{a['share']:.3f}" for a in c["ancestry"]]), ("grade", "L: voxel FE, calibrated each run")])
    w.close("MetadataSet")

    pl = A["plan"]
    w.open("MetadataSet", name="cam", cf="value", reference="shop assumptions in pipeline/specimens.json (grade S)")
    mset(w, "stock", [("size-mm", pl["stock_mm"]), ("mass-kg", pl["stock_kg"]), ("buy-to-fly", pl["buy_to_fly"]), ("chips-kg", pl["chips_kg"])])
    w.open("MetadataSet", name="setups", cf="value")
    for k, items in pl["setups"].items():
        md(w, k, items)
    w.close("MetadataSet")
    w.open("MetadataSet", name="drill-chart", cf="value")
    for r in A["chart"]:
        if r["built"]:
            mset(w, r["op"], [("d-mm", r["d"]), ("measured-d-mm", r["measured_d"]), ("depth-mm", r["depth"]), ("drill-mm", r["drill"]),
                              ("iso273", r["iso273"]), ("axis", r["axis"]), ("origin-mm", r["origin"])])
        else:
            mset(w, r["op"], [("built", False)])
    w.close("MetadataSet")
    mset(w, "time", [("cycle-min", pl["cycle_min"]), ("setups", pl["n_setups"]), ("rough-min", pl["rough_min"]), ("finish-min", pl["finish_min"])])
    md(w, "unit-cost-usd", [f"q{r['q']}:{r['unit_usd']}" for r in pl["curve"]])
    w.close("MetadataSet")

    w.open("MetadataSet", name="thread", cf="value", reference="every downstream reference, resolved as a face query against the as-built B-rep")
    t = A["thread"]
    md(w, "index", t["index"])
    md(w, "bound", t["bound"]); md(w, "missing", t["missing"]); md(w, "misbound", t["misbound"])
    for r in A["refs"]:
        mset(w, "ref", [("ref", r["ref"]), ("consumer", r["consumer"]), ("status", r["status"]), ("detail", r["detail"]),
                        ("faces", [A["faces"][i]["name"] for i in r["faces"]][:24])])
    w.close("MetadataSet")

    w.open("MetadataSet", name="evidence", cf="value", reference="loom.block/1 grades")
    for cl in A["claims"]:
        mset(w, cl["witness"], [("status", cl["status"]), ("grade", cl["grade"]), ("source", cl.get("source", "")),
                                ("value", cl["value"] if cl["value"] is not None else "null"),
                                ("expectation", cl["expectation"] if cl["expectation"] is not None else "null"),
                                ("detail", (cl.get("detail") or "")[:400])])
    w.close("MetadataSet")
    mset(w, "readiness", [("score", A["readiness"]["score"])] + [(x["k"], x["v"]) for x in A["readiness"]["components"]])
    w.close("MetadataSet")
    w.close("WorldInfo")

    # ------------------------------------------------------------------ views
    lo, hi = A["bbox"]
    cx, cy, cz = [(a + b) / 2 for a, b in zip(lo, hi)]
    R = max(b - a for a, b in zip(lo, hi)) * 1.6
    # world is Y-up after the CADPart rotation (x, y, z)_src -> (x, z, -y)
    w.leaf("Viewpoint", DEF_="VP_iso", description="Isometric", position=f"{num(cx + R)} {num(cz + R * 0.8)} {num(-cy + R)}",
           orientation="-0.590284 0.769274 0.244504 0.987861", centerOfRotation=f"{num(cx)} {num(cz)} {num(-cy)}")
    w.leaf("Viewpoint", DEF_="VP_top", description="Top (source +Z)", position=f"{num(cx)} {num(cz + R * 1.4)} {num(-cy)}",
           orientation="1 0 0 -1.570796", centerOfRotation=f"{num(cx)} {num(cz)} {num(-cy)}")
    w.leaf("Viewpoint", DEF_="VP_front", description="Front (source -Y)", position=f"{num(cx)} {num(cz)} {num(-cy + R * 1.4)}",
           centerOfRotation=f"{num(cx)} {num(cz)} {num(-cy)}")
    for H in A["holes"]:
        if "r_mean" in H:
            o = H["origin"]
            w.leaf("Viewpoint", DEF_=f"VP_{H['op']}", description=f"Bore {H['op']} D{H['d']:g}",
                   position=f"{num(o[0])} {num(cz + R)} {num(-o[1])}" if H["axis"][2] else f"{num(o[0] - R)} {num(o[2])} {num(-o[1])}",
                   orientation="1 0 0 -1.570796" if H["axis"][2] else "0 1 0 -1.570796", centerOfRotation=f"{num(o[0])} {num(o[2])} {num(-o[1])}")
    w.leaf("NavigationInfo", type='"EXAMINE" "ANY"', headlight="true")
    w.leaf("Background", skyColor="0.035 0.043 0.058")

    # ------------------------------------------------------------------ product structure
    ops = [o["id"] for o in A["ops"]]
    w.open("CADLayer", DEF_=f"LAYER_{A['name']}", name=f"{A['name']}: part layer")
    w.open("CADAssembly", DEF_=f"ASM_{A['name']}", name=A["title"])
    w.open("CADPart", DEF_=f"PART_{A['name']}", name=A["name"], rotation="1 0 0 -1.570796")
    mset(w, "x3dcad:part", [("material", A["material"]["name"]), ("mass-g", A["mass"]["mass_g"]), ("step", "part.step"),
                            ("step-sha256", A["step_sha256"]), ("faces", len(A["faces"]))], cf="metadata")
    used_app = set()
    for i, f in enumerate(A["faces"]):
        op = ops[f["born"]] if f["born"] is not None and f["born"] < len(ops) else "unknown"
        w.open("CADFace", DEF_=f"F{i:03d}", name=f["name"])
        mset(w, "x3dcad:face", [("carrier", f["carrier"]), ("kind", f["kind"]), ("born-of", op),
                                ("touched-by", [ops[t] for t in f["touched"]] or ["none"]), ("loops", f["loops"]), ("orientation-repaired", f["flipped"]),
                                ("area-mm2", float(f["area"])), ("normal", f["n"]) if f["kind"] == "plane" else ("normal", "curved"),
                                ("vonmises-max-MPa", round(f["vm_max"], 2))], cf="metadata")
        w.open("Shape", cf="shape")
        if op in used_app:
            w.leaf("Appearance", USE_=f"APP_{op}")
        else:
            used_app.add(op)
            col = PALETTE[ops.index(op) % len(PALETTE)] if op in ops else "#888888"
            w.open("Appearance", DEF_=f"APP_{op}")
            w.leaf("PhysicalMaterial", baseColor=hexrgb(col), metallic="0.85", roughness="0.38")
            w.close("Appearance")
        P = A["mesh"]["pos"][i]
        T = A["mesh"]["tri"][i]
        if elide and len(P) > 18:
            idx = " ".join(map(str, T[:9])) + f" ... ({len(T)} indices)"
            pts = " ".join(num(x, 3) for x in P[:9]) + f" ... ({len(P)//3} points)"
        else:
            idx = " ".join(map(str, T))
            pts = " ".join(num(x, 3) for x in P)
        w.open("IndexedTriangleSet", solid="true", normalPerVertex="false", index=idx)
        w.leaf("Coordinate", point=pts)
        w.close("IndexedTriangleSet")
        w.close("Shape")
        w.close("CADFace")
    w.close("CADPart")
    w.close("CADAssembly")
    w.close("CADLayer")
    w.close("Scene")
    w.close("X3D")
    text = "\n".join(w.lines) + "\n"
    name = "hub.display.x3d" if elide else "hub.x3d"
    (out_dir / name).write_text(text)
    if not elide:
        A["lint"] = lint(text)
        write(A, out_dir, elide=True)
        A["scad"] = scad(A)
        (out_dir / "part.scad").write_text(A["scad"])
        A["hub_bytes"] = len(text.encode())
    else:
        A["hub_display"] = text
    return text


ALLOWED = {"X3D", "head", "component", "unit", "meta", "Scene", "WorldInfo", "MetadataSet", "MetadataString", "MetadataDouble",
           "MetadataInteger", "MetadataBoolean", "MetadataFloat", "Viewpoint", "NavigationInfo", "Background", "CADLayer",
           "CADAssembly", "CADPart", "CADFace", "Shape", "Appearance", "PhysicalMaterial", "IndexedTriangleSet", "Coordinate"}


def lint(text):
    """Well-formedness (stdlib expat) + the hub's own structural rules. Not an XSD validation."""
    out = []
    root = ET.fromstring(text.split("\n", 2)[2])  # drop the XML decl + DOCTYPE for expat
    n = sum(1 for _ in root.iter())
    out.append(dict(rule="xml-wellformed", status="pass", grade="C", detail=f"{n} elements parsed by expat"))
    bad = sorted({e.tag for e in root.iter()} - ALLOWED)
    out.append(dict(rule="node-vocabulary", status="pass" if not bad else "fail", grade="C",
                    detail="every element is a CADInterchange-profile node or statement" if not bad else f"unexpected: {bad}"))
    faces = list(root.iter("CADFace"))
    ok = all(len([c for c in f if c.tag == "Shape" and c.get("containerField") == "shape"]) == 1 for f in faces)
    out.append(dict(rule="cadface-one-shape", status="pass" if ok else "fail", grade="C", detail=f"{len(faces)} CADFace, each with exactly one Shape in containerField='shape'"))
    ok = all(c.get("containerField") in ("value", "metadata") for ms in root.iter("MetadataSet") for c in ms if c.tag.startswith("Metadata"))
    out.append(dict(rule="metadata-containerfield", status="pass" if ok else "fail", grade="C", detail="Metadata children of a MetadataSet use containerField='value'"))
    defs = [e.get("DEF") for e in root.iter() if e.get("DEF")]
    out.append(dict(rule="def-unique", status="pass" if len(defs) == len(set(defs)) else "fail", grade="C", detail=f"{len(defs)} DEF names, all unique"))
    uses = {e.get("USE") for e in root.iter() if e.get("USE")}
    out.append(dict(rule="use-resolves", status="pass" if uses <= set(defs) else "fail", grade="C", detail=f"{len(uses)} USE targets resolve"))
    tri_ok = True
    for its in root.iter("IndexedTriangleSet"):
        idx = its.get("index").split()
        npts = len(its.find("Coordinate").get("point").split()) // 3
        if len(idx) % 3 or (idx and max(map(int, idx)) >= npts):
            tri_ok = False
    out.append(dict(rule="triangle-index-range", status="pass" if tri_ok else "fail", grade="C", detail="index count divisible by 3 and inside the Coordinate"))
    units = [u.get("category") for u in root.iter("unit")]
    out.append(dict(rule="units-declared", status="pass" if "length" in units else "fail", grade="C", detail=f"UNIT statements: {units}"))
    out.append(dict(rule="x3d-schema-validity", status="not_run", grade="S", detail="no XSD/Schematron validator was run; the rules above are the hub's own"))
    return out


def scad(A):
    """The tape, re-expressed as OpenSCAD: a second producer, emitted not evaluated."""
    L = [f"// x3d.cad: OpenSCAD re-expression of {A['name']} (tape sha256 {A['tape_sha256'][:16]})",
         "// EMITTED, NOT EVALUATED: OpenSCAD is not installed on the machine that wrote this (grade L).",
         "// Source frame: Z-up, millimetres. Each module is one tape op; part_id() names survive as echo records.",
         "$fn = 64;", ""]
    body = None
    for op in A["ops"]:
        k, p, i = op["kind"], op["params"], op["id"]
        if k == "l_bracket":
            s = (f"rotate([90,0,0]) translate([0,0,-{num(p['width'])}]) linear_extrude({num(p['width'])}) "
                 f"polygon([[0,0],[{num(p['arm'])},0],[{num(p['arm'])},{num(p['thick'])}],[{num(p['thick'])},{num(p['thick'])}],[{num(p['thick'])},{num(p['wall'])}],[0,{num(p['wall'])}]]);")
            body = f"/* {i} */ {s}"
        elif k in ("plate", "box"):
            mn, mx = p["min"], p["max"]
            body = f"/* {i} */ translate([{','.join(num(v) for v in mn)}]) cube([{','.join(num(b - a) for a, b in zip(mn, mx))}]);"
        elif k in ("boss", "pin"):
            body = f"union() {{\n  {body}\n  /* {i} */ translate([{num(p['cx'])},{num(p['cy'])},0]) cylinder(r={num(p['r'])}, h=SURFACE_Z_{i}+{num(p['h'])});\n}}"
        elif k == "through_hole":
            body = f"difference() {{\n  {body}\n  /* {i} */ translate([{num(p['cx'])},{num(p['cy'])},-1]) cylinder(r={num(p['r'])}, h=1000);\n}}"
        elif k == "hole_along":
            o, a = p["origin"], p["axis"]
            ang = "[0,90,0]" if abs(a[0]) > 0.5 else ("[-90,0,0]" if abs(a[1]) > 0.5 else "[0,0,0]")
            body = f"difference() {{\n  {body}\n  /* {i} */ translate([{','.join(num(v) for v in o)}]) rotate({ang}) cylinder(r={num(p['r'])}, h={num(p['depth'])});\n}}"
        elif k == "chamfer":
            body = f"difference() {{\n  {body}\n  /* {i} chamfer leg {num(p['leg'])} x {num(p['length'])}: tool prism at nose {p['nose']} */\n}}"
        elif k == "slot":
            body = (f"difference() {{\n  {body}\n  /* {i} */ translate([{num(p['cx'])},{num(p['cy'])},-1]) hull() {{ "
                    f"translate([-{num(p['length']/2)},0,0]) cylinder(r={num(p['r'])},h=1000); translate([{num(p['length']/2)},0,0]) cylinder(r={num(p['r'])},h=1000); }}\n}}")
    surf = []
    for op in A["ops"]:
        if op["kind"] in ("boss", "pin"):
            st = next((s for s in A["fragility"] if s["op"] == op["id"]), {})
            import re
            m = re.search(r"at z=([\d.]+)", st.get("note", ""))
            surf.append(f"SURFACE_Z_{op['id']} = {m.group(1) if m else 0};  // where the kernel stood the boss")
    return "\n".join(L + surf + ["", f"module part_{A['name']}() {{", "  " + (body or "").replace("\n", "\n  "), "}", "",
                                 f"echo(str(\"X3D_META:\", \"{{\\\"part\\\":\\\"{A['name']}\\\",\\\"tape\\\":\\\"{A['tape_sha256'][:16]}\\\"}}\"));",
                                 f"part_{A['name']}();", ""])
