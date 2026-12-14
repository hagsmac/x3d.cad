"""The AEC specimen: one wall, one opening, one window, as IFC4 and as the X3D hub.

The point: IFC's geometry is *implicit*. A wall is a rectangle extruded 2700 mm;
the hole is not in the wall, it is a separate IfcOpeningElement linked by an
IfcRelVoidsElement ("subtract this"), and the window is linked to the opening by
IfcRelFillsElement. That is an instruction tape, exactly like the mlab:ops tape:
  extrude(profile) -> void(opening) -> fill(window)
Here the tape is evaluated exactly (axis-aligned boxes need no kernel) and the
result is written as CADFaces, with GUIDs, classes and property sets as metadata.

Writes runs/wall/{wall.ifc, hub.x3d, hub.display.x3d} and returns the analysis.
"""
import hashlib
import json
import re
import uuid
import xml.etree.ElementTree as ET
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parent.parent
B64 = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$"

L, T, H = 4000.0, 200.0, 2700.0            # wall length x, thickness y, height z (mm)
OX0, OX1, OZ0, OZ1 = 1400.0, 2600.0, 900.0, 2400.0   # opening
FR, FD = 60.0, 70.0                        # window frame member width, depth
GL = 8.0                                   # glass thickness
RHO_CONCRETE = 2.4e-6                      # kg/mm^3 (2400 kg/m^3)


def ifc_guid(name):
    """IFC compressed GUID (22 chars) of a deterministic uuid5."""
    n = uuid.uuid5(uuid.NAMESPACE_URL, "x3d.cad/wall/" + name).int
    chars = [B64[(n >> 126) & 0x3]]
    for i in range(21):
        chars.append(B64[(n >> (120 - 6 * i)) & 0x3F])
    return "".join(chars)


def quad(a, b, c, d):
    return [a, b, c, d]


def box_faces(x0, x1, y0, y1, z0, z1):
    """Six outward quads of an axis-aligned box, CCW seen from outside."""
    p = lambda x, y, z: (x, y, z)
    return {
        "-x": [p(x0, y0, z0), p(x0, y0, z1), p(x0, y1, z1), p(x0, y1, z0)],
        "+x": [p(x1, y0, z0), p(x1, y1, z0), p(x1, y1, z1), p(x1, y0, z1)],
        "-y": [p(x0, y0, z0), p(x1, y0, z0), p(x1, y0, z1), p(x0, y0, z1)],
        "+y": [p(x0, y1, z0), p(x0, y1, z1), p(x1, y1, z1), p(x1, y1, z0)],
        "-z": [p(x0, y0, z0), p(x0, y1, z0), p(x1, y1, z0), p(x1, y0, z0)],
        "+z": [p(x0, y0, z1), p(x1, y0, z1), p(x1, y1, z1), p(x0, y1, z1)],
    }


def mesh_of(quads):
    P, Tr = [], []
    for q in quads:
        b = len(P)
        P += q
        Tr += [[b, b + 1, b + 2], [b, b + 2, b + 3]]
    return np.array(P, float), np.array(Tr, int)


def wall_faces():
    """Box minus opening box, evaluated exactly: 6 + 4 reveal faces."""
    F = []
    # front (-y) and back (+y) with the opening: four rectangles each
    for side, y in (("-y", 0.0), ("+y", T)):
        rects = [(0, OX0, 0, H), (OX1, L, 0, H), (OX0, OX1, 0, OZ0), (OX0, OX1, OZ1, H)]
        qs = []
        for x0, x1, z0, z1 in rects:
            q = box_faces(x0, x1, y, y, z0, z1)[side]
            qs.append(q)
        F.append((f"wall face {side}", "plane", qs))
    bf = box_faces(0, L, 0, T, 0, H)
    for side in ("-x", "+x", "-z", "+z"):
        F.append((f"wall face {side}", "plane", [bf[side]]))
    ob = box_faces(OX0, OX1, 0, T, OZ0, OZ1)
    # reveals: the opening's faces, reversed so they point into the void (out of the wall)
    for side, label in (("-x", "jamb left"), ("+x", "jamb right"), ("-z", "sill"), ("+z", "head")):
        F.append((f"reveal {label}", "plane", [list(reversed(ob[side]))]))
    return F


def window_parts():
    y0, y1 = (T - FD) / 2, (T + FD) / 2
    members = {
        "frame jamb L": (OX0, OX0 + FR, y0, y1, OZ0, OZ1),
        "frame jamb R": (OX1 - FR, OX1, y0, y1, OZ0, OZ1),
        "frame sill": (OX0 + FR, OX1 - FR, y0, y1, OZ0, OZ0 + FR),
        "frame head": (OX0 + FR, OX1 - FR, y0, y1, OZ1 - FR, OZ1),
        "glazing": (OX0 + FR, OX1 - FR, (T - GL) / 2, (T + GL) / 2, OZ0 + FR, OZ1 - FR),
    }
    return members


def signed_volume(P, Tr):
    a, b, c = P[Tr[:, 0]], P[Tr[:, 1]], P[Tr[:, 2]]
    return float(np.einsum("ij,ij->i", a, np.cross(b, c)).sum() / 6)


def write_ifc(G):
    """IFC4 SPF, hand-rolled and deterministic. Entity numbers are stable."""
    E = []

    def e(s):
        E.append(s)
        return f"#{len(E)}"

    pt = lambda x, y, z: e(f"IFCCARTESIANPOINT(({x:.1f},{y:.1f},{z:.1f}))")
    dr = lambda x, y, z: e(f"IFCDIRECTION(({x:.1f},{y:.1f},{z:.1f}))")
    o, zx, xx = pt(0, 0, 0), dr(0, 0, 1), dr(1, 0, 0)
    ax0 = e(f"IFCAXIS2PLACEMENT3D({o},{zx},{xx})")
    ctx = e(f"IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,{ax0},$)")
    body = e(f"IFCGEOMETRICREPRESENTATIONSUBCONTEXT('Body','Model',*,*,*,*,{ctx},$,.MODEL_VIEW.,$)")
    u1 = e("IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.)")
    u2 = e("IFCSIUNIT(*,.AREAUNIT.,$,.SQUARE_METRE.)")
    u3 = e("IFCSIUNIT(*,.VOLUMEUNIT.,$,.CUBIC_METRE.)")
    u4 = e("IFCSIUNIT(*,.PLANEANGLEUNIT.,$,.RADIAN.)")
    ua = e(f"IFCUNITASSIGNMENT(({u1},{u2},{u3},{u4}))")
    proj = e(f"IFCPROJECT('{G['project']}',$,'x3d.cad wall specimen',$,$,$,$,({ctx}),{ua})")
    lp0 = e(f"IFCLOCALPLACEMENT($,{ax0})")
    site = e(f"IFCSITE('{G['site']}',$,'Site',$,$,{lp0},$,$,.ELEMENT.,$,$,$,$,$)")
    lp1 = e(f"IFCLOCALPLACEMENT({lp0},{e(f'IFCAXIS2PLACEMENT3D({o},$,$)')})")
    bldg = e(f"IFCBUILDING('{G['building']}',$,'Pavilion',$,$,{lp1},$,$,.ELEMENT.,$,$,$)")
    lp2 = e(f"IFCLOCALPLACEMENT({lp1},{e(f'IFCAXIS2PLACEMENT3D({o},$,$)')})")
    storey = e(f"IFCBUILDINGSTOREY('{G['storey']}',$,'Level 0',$,$,{lp2},$,$,.ELEMENT.,0.)")
    e(f"IFCRELAGGREGATES('{G['agg1']}',$,$,$,{proj},({site}))")
    e(f"IFCRELAGGREGATES('{G['agg2']}',$,$,$,{site},({bldg}))")
    e(f"IFCRELAGGREGATES('{G['agg3']}',$,$,$,{bldg},({storey}))")
    # wall: rectangle profile (centred) extruded up
    prof_pl = e(f"IFCAXIS2PLACEMENT2D({e(f'IFCCARTESIANPOINT(({L/2:.1f},{T/2:.1f}))')},$)")
    prof = e(f"IFCRECTANGLEPROFILEDEF(.AREA.,'wall footprint',{prof_pl},{L:.1f},{T:.1f})")
    ext = e(f"IFCEXTRUDEDAREASOLID({prof},{ax0},{zx},{H:.1f})")
    rep = e(f"IFCSHAPEREPRESENTATION({body},'Body','SweptSolid',({ext}))")
    pds = e(f"IFCPRODUCTDEFINITIONSHAPE($,$,({rep}))")
    lpw = e(f"IFCLOCALPLACEMENT({lp2},{e(f'IFCAXIS2PLACEMENT3D({o},$,$)')})")
    wall = e(f"IFCWALL('{G['wall']}',$,'W-01 external wall',$,$,{lpw},{pds},'W-01',.SOLIDWALL.)")
    # opening: a box extruded through the wall thickness
    op_pl = e(f"IFCAXIS2PLACEMENT2D({e(f'IFCCARTESIANPOINT(({(OX0+OX1)/2:.1f},{(OZ0+OZ1)/2:.1f}))')},$)")
    op_prof = e(f"IFCRECTANGLEPROFILEDEF(.AREA.,'opening',{op_pl},{OX1-OX0:.1f},{OZ1-OZ0:.1f})")
    # local Z = -Y (extrude from the back face y=T towards y=0), local X = +X, so local Y = Z x X = +Z (up)
    op_ax = e(f"IFCAXIS2PLACEMENT3D({pt(0, T, 0)},{dr(0, -1, 0)},{dr(1, 0, 0)})")
    op_ext = e(f"IFCEXTRUDEDAREASOLID({op_prof},{op_ax},{zx},{T:.1f})")
    op_rep = e(f"IFCSHAPEREPRESENTATION({body},'Body','SweptSolid',({op_ext}))")
    op_pds = e(f"IFCPRODUCTDEFINITIONSHAPE($,$,({op_rep}))")
    lpo = e(f"IFCLOCALPLACEMENT({lpw},{e(f'IFCAXIS2PLACEMENT3D({o},$,$)')})")
    opening = e(f"IFCOPENINGELEMENT('{G['opening']}',$,'O-01',$,$,{lpo},{op_pds},$,.OPENING.)")
    e(f"IFCRELVOIDSELEMENT('{G['voids']}',$,$,$,{wall},{opening})")
    lpwin = e(f"IFCLOCALPLACEMENT({lpo},{e(f'IFCAXIS2PLACEMENT3D({o},$,$)')})")
    win = e(f"IFCWINDOW('{G['window']}',$,'WIN-01 fixed light',$,$,{lpwin},$,'WIN-01',{OZ1-OZ0:.1f},{OX1-OX0:.1f},.WINDOW.,.SINGLE_PANEL.,$)")
    e(f"IFCRELFILLSELEMENT('{G['fills']}',$,$,$,{opening},{win})")
    e(f"IFCRELCONTAINEDINSPATIALSTRUCTURE('{G['contain']}',$,$,$,({wall},{win}),{storey})")
    ps = [e("IFCPROPERTYSINGLEVALUE('IsExternal',$,IFCBOOLEAN(.T.),$)"),
          e("IFCPROPERTYSINGLEVALUE('LoadBearing',$,IFCBOOLEAN(.T.),$)"),
          e("IFCPROPERTYSINGLEVALUE('FireRating',$,IFCLABEL('REI 120'),$)"),
          e("IFCPROPERTYSINGLEVALUE('ThermalTransmittance',$,IFCTHERMALTRANSMITTANCEMEASURE(0.28),$)")]
    pset = e(f"IFCPROPERTYSET('{G['pset_wall']}',$,'Pset_WallCommon',$,({','.join(ps)}))")
    e(f"IFCRELDEFINESBYPROPERTIES('{G['rdp_wall']}',$,$,$,({wall}),{pset})")
    qs = [e(f"IFCQUANTITYLENGTH('Length',$,$,{L:.1f},$)"), e(f"IFCQUANTITYLENGTH('Width',$,$,{T:.1f},$)"),
          e(f"IFCQUANTITYLENGTH('Height',$,$,{H:.1f},$)"),
          e(f"IFCQUANTITYVOLUME('GrossVolume',$,$,{L*T*H/1e9:.4f},$)"),
          e(f"IFCQUANTITYVOLUME('NetVolume',$,$,{(L*T*H-(OX1-OX0)*T*(OZ1-OZ0))/1e9:.4f},$)"),
          e(f"IFCQUANTITYAREA('NetSideArea',$,$,{(L*H-(OX1-OX0)*(OZ1-OZ0))/1e6:.4f},$)")]
    qto = e(f"IFCELEMENTQUANTITY('{G['qto_wall']}',$,'Qto_WallBaseQuantities',$,$,({','.join(qs)}))")
    e(f"IFCRELDEFINESBYPROPERTIES('{G['rdq_wall']}',$,$,$,({wall}),{qto})")
    pw = [e("IFCPROPERTYSINGLEVALUE('IsExternal',$,IFCBOOLEAN(.T.),$)"),
          e("IFCPROPERTYSINGLEVALUE('ThermalTransmittance',$,IFCTHERMALTRANSMITTANCEMEASURE(1.2),$)"),
          e("IFCPROPERTYSINGLEVALUE('GlazingAreaFraction',$,IFCPOSITIVERATIOMEASURE(0.83),$)")]
    psw = e(f"IFCPROPERTYSET('{G['pset_win']}',$,'Pset_WindowCommon',$,({','.join(pw)}))")
    e(f"IFCRELDEFINESBYPROPERTIES('{G['rdp_win']}',$,$,$,({win}),{psw})")
    head = ("ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [DesignTransferView_V1.0]'),'2;1');\n"
            "FILE_NAME('wall.ifc','',(''),(''),'x3d.cad ifc_wall.py','x3d.cad','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n")
    body_txt = "\n".join(f"#{i+1}={s};" for i, s in enumerate(E))
    return head + body_txt + "\nENDSEC;\nEND-ISO-10303-21;\n"


def ifc_graph(text):
    """Every entity and every #ref edge: IFC is a flat relational graph, not a tree."""
    nodes, edges = [], []
    for m in re.finditer(r"^#(\d+)=(IFC\w+)\((.*)\);$", text, re.M):
        i, cls, args = int(m.group(1)), m.group(2), m.group(3)
        name = re.search(r"'([^']*)'", args)
        cat = ("relationship" if cls.startswith("IFCREL") else
               "spatial" if cls in ("IFCPROJECT", "IFCSITE", "IFCBUILDING", "IFCBUILDINGSTOREY") else
               "product" if cls in ("IFCWALL", "IFCWINDOW", "IFCOPENINGELEMENT") else
               "property" if cls.startswith(("IFCPROPERTY", "IFCQUANTITY", "IFCELEMENTQUANTITY")) else
               "unit" if "UNIT" in cls else "geometry")
        nodes.append(dict(id=i, cls=cls, cat=cat, label=name.group(1) if name else ""))
        for r in re.findall(r"#(\d+)", args):
            edges.append([i, int(r)])
    return nodes, edges


def build():
    out = ROOT / "runs" / "wall"
    out.mkdir(parents=True, exist_ok=True)
    G = {k: ifc_guid(k) for k in ("project", "site", "building", "storey", "agg1", "agg2", "agg3", "wall", "opening", "voids",
                                   "window", "fills", "contain", "pset_wall", "rdp_wall", "qto_wall", "rdq_wall", "pset_win", "rdp_win")}
    text = write_ifc(G)
    (out / "wall.ifc").write_text(text)
    nodes, edges = ifc_graph(text)

    parts = []
    wf = wall_faces()
    faces = []
    for name, kind, quads in wf:
        P, Tr = mesh_of(quads)
        faces.append(dict(name=name, kind=kind, P=P, T=Tr, part="W-01"))
    for name, bx in window_parts().items():
        for side, q in box_faces(*bx).items():
            P, Tr = mesh_of([q])
            faces.append(dict(name=f"{name} {side}", kind="plane", P=P, T=Tr, part="WIN-01" if name != "glazing" else "WIN-01 glazing"))
    vol_wall = sum(signed_volume(f["P"], f["T"]) for f in faces if f["part"] == "W-01")
    net_expected = L * T * H - (OX1 - OX0) * T * (OZ1 - OZ0)
    vol_win = sum(signed_volume(f["P"], f["T"]) for f in faces if f["part"] != "W-01")
    q = re.search(r"'NetVolume',\$,\$,([\d.]+)", text)
    claims = [
        dict(witness="net-volume-vs-Qto", status="pass" if abs(vol_wall / 1e9 - float(q.group(1))) < 1e-4 else "fail", grade="C",
             value=round(vol_wall / 1e9, 6), unit="m^3", expectation=float(q.group(1)), tolerance=1e-4,
             detail="divergence theorem over the evaluated wall faces vs the Qto_WallBaseQuantities.NetVolume written in the IFC", source="x3d.cad ifc_wall"),
        dict(witness="void-evaluated", status="pass" if abs(vol_wall - net_expected) < 1e-3 else "fail", grade="C", value=round(vol_wall, 1),
             unit="mm^3", expectation=net_expected, tolerance=1e-3, detail="IfcRelVoidsElement applied: box minus opening box, exact", source="x3d.cad ifc_wall"),
        dict(witness="guid-format", status="pass" if all(len(g) == 22 and g[0] in "0123" for g in G.values()) else "fail", grade="C",
             value=len(G), unit="GUIDs", expectation=None, tolerance=None, detail="22-char IFC base64, first char encodes 2 bits", source="x3d.cad ifc_wall"),
        dict(witness="ifc-schema-validity", status="not_run", grade="S", value=None, unit=None, expectation=None, tolerance=None,
             detail="hand-written IFC4 SPF; no IFC reader (IfcOpenShell) was run on it here. Open it in Bonsai/BIMvision to check.", source="x3d.cad ifc_wall"),
    ]
    A = dict(name="wall", title="External wall W-01 + window WIN-01 (IFC4)", role="the AEC specimen: IFC's implicit geometry is a tape too",
             guids=G, ifc_text=text, ifc_bytes=len(text.encode()), ifc_sha256=hashlib.sha256(text.encode()).hexdigest(),
             graph=dict(nodes=nodes, edges=edges), claims=claims,
             mass=dict(volume=vol_wall, mass_kg=vol_wall * RHO_CONCRETE, window_volume=vol_win),
             tape=[dict(step="extrude", ifc="IfcExtrudedAreaSolid(IfcRectangleProfileDef 4000x200, depth 2700)", x3d="mlab: plate min 0 0 0 max 4000 200 2700"),
                   dict(step="void", ifc="IfcRelVoidsElement(W-01, O-01: box 1200x1500 through 200)", x3d="mlab: pocket (a box cut) - not in the kernel vocabulary yet"),
                   dict(step="fill", ifc="IfcRelFillsElement(O-01, WIN-01)", x3d="CADPart WIN-01 placed in the opening's frame")],
             faces=[dict(i=i, name=f["name"], kind=f["kind"], part=f["part"], area=float(0.5 * np.linalg.norm(np.cross(f["P"][f["T"][:, 1]] - f["P"][f["T"][:, 0]], f["P"][f["T"][:, 2]] - f["P"][f["T"][:, 0]]), axis=1).sum()))
                    for i, f in enumerate(faces)],
             mesh=dict(pos=[f["P"].ravel().tolist() for f in faces], tri=[f["T"].ravel().tolist() for f in faces]),
             bbox=[[0, 0, 0], [L, T, H]])
    A["hub_display"], A["hub_bytes"] = write_x3d(A, faces, out)
    return A


def write_x3d(A, faces, out):
    import emit
    from emit import W, mset, md, mfstr, num
    texts = {}
    for elide in (False, True):
        w = W()
        w.raw("<?xml version='1.0' encoding='UTF-8'?>")
        w.raw("<!DOCTYPE X3D PUBLIC 'ISO//Web3D//DTD X3D 4.0//EN' 'https://www.web3d.org/specifications/x3d-4.0.dtd'>")
        w.open("X3D", profile="CADInterchange", version="4.0")
        w.open("head")
        w.leaf("unit", category="length", name="millimetre", conversionFactor="0.001")
        w.leaf("meta", name="title", content=A["title"])
        w.leaf("meta", name="x3dcad:ifc-sha256", content=A["ifc_sha256"])
        w.leaf("meta", name="x3dcad:mapping", content="IfcBuildingStorey->CADLayer, IfcBuilding->CADAssembly, IfcElement->CADPart, evaluated face->CADFace")
        w.close("head")
        w.open("Scene")
        w.open("WorldInfo", title=A["title"])
        w.open("MetadataSet", name="x3dcad:hub", cf="metadata", reference="IFC4 ADD2 TC1 (ISO 16739-1)")
        mset(w, "ifc", [("url", "wall.ifc"), ("sha256", A["ifc_sha256"]), ("entities", len(A["graph"]["nodes"])),
                        ("relationships", sum(n["cat"] == "relationship" for n in A["graph"]["nodes"]))])
        w.open("MetadataSet", name="tape", cf="value")
        for t in A["tape"]:
            mset(w, t["step"], [("ifc", t["ifc"]), ("x3d", t["x3d"])])
        w.close("MetadataSet")
        w.close("MetadataSet")
        w.close("WorldInfo")
        w.leaf("Viewpoint", description="Street", position="2000 1350 9000", centerOfRotation="2000 1350 -100")
        w.open("CADLayer", name=f"IfcBuildingStorey Level 0 [{A['guids']['storey']}]")
        w.open("CADAssembly", name=f"IfcBuilding Pavilion [{A['guids']['building']}]")
        for part, guid, cls, psets in (("W-01", A["guids"]["wall"], "IfcWall", [("Pset_WallCommon.FireRating", "REI 120"), ("Pset_WallCommon.ThermalTransmittance", 0.28), ("Qto_WallBaseQuantities.NetVolume", round(A["mass"]["volume"] / 1e9, 4))]),
                                       ("WIN-01", A["guids"]["window"], "IfcWindow", [("Pset_WindowCommon.ThermalTransmittance", 1.2), ("fills", f"IfcOpeningElement O-01 [{A['guids']['opening']}]")])):
            w.open("CADPart", DEF_=f"P_{part.replace('-', '_')}", name=part, rotation="1 0 0 -1.570796")
            mset(w, "ifc", [("GlobalId", guid), ("class", cls)] + psets, cf="metadata")
            col = "0.72 0.70 0.66" if part == "W-01" else "0.36 0.33 0.30"
            first = True
            for i, f in enumerate(faces):
                if not f["part"].startswith(part):
                    continue
                w.open("CADFace", DEF_=f"WF{i:02d}", name=f["name"])
                w.open("Shape", cf="shape")
                glass = "glazing" in f["part"]
                key = "glass" if glass else part
                if key in texts.get("_apps", set()):
                    w.leaf("Appearance", USE_=f"APPW_{key.replace('-', '_')}")
                else:
                    texts.setdefault("_apps", set()).add(key)
                    w.open("Appearance", DEF_=f"APPW_{key.replace('-', '_')}")
                    w.leaf("PhysicalMaterial", baseColor="0.55 0.75 0.85" if glass else col, roughness="0.05" if glass else "0.85",
                           transparency="0.7" if glass else None)
                    w.close("Appearance")
                P = f["P"].ravel().tolist()
                Tr = f["T"].ravel().tolist()
                w.open("IndexedTriangleSet", solid="true", index=" ".join(map(str, Tr)))
                w.leaf("Coordinate", point=" ".join(num(x, 1) for x in P) if not elide or len(P) < 40 else " ".join(num(x, 1) for x in P[:12]) + f" ... ({len(P)//3} points)")
                w.close("IndexedTriangleSet")
                w.close("Shape")
                w.close("CADFace")
            w.close("CADPart")
        w.close("CADAssembly")
        w.close("CADLayer")
        w.close("Scene")
        w.close("X3D")
        t = "\n".join(w.lines) + "\n"
        texts.pop("_apps", None)
        (out / ("hub.display.x3d" if elide else "hub.x3d")).write_text(t)
        texts[elide] = t
    ET.fromstring(texts[False].split("\n", 2)[2])  # well-formed or raise
    return texts[True], len(texts[False].encode())


if __name__ == "__main__":
    A = build()
    print(json.dumps({k: A[k] for k in ("guids", "mass", "claims")}, indent=1, default=float)[:2500])
    print(len(A["graph"]["nodes"]), "entities", len(A["graph"]["edges"]), "refs")
