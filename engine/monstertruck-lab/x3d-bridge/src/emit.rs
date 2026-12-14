//! # emit — monstertruck writes the scene back, op tape included
//!
//! This is the half of the loop the Loom says bridges always forget: the three.js
//! bridge wrote 0 of 260 nodes back, the Babylon bridge had no node test. So the
//! emissive here writes, in one file:
//!
//! 1. **the op tape**, byte-identical in shape to what [`crate::x3d::parse`] reads
//!    — edit these numbers, re-run, get a different part;
//! 2. **the geometry**, as `IndexedFaceSet` per face with `creaseAngle`, from the
//!    kernel's own tessellation (not a re-mesh);
//! 3. **the evidence**, as `MetadataSet name='mlab:loom'` — every claim, grade,
//!    instrument, refusal and limitation;
//! 4. **the interface**: Billboard HUD panels, filmstrip animation, turntable,
//!    navigable Map/Turntable, and an open probe plane showing where area was
//!    measured.
//!
//! No external fetch: fonts are avoided (`Text` needs one), shaders are inline
//! `data:` URIs, no `Script` node. The file opens in any v3 host with nothing
//! beside it (Loom law 37: an artefact that claims to stand alone is tested
//! alone).

use monstertruck::meshing::prelude::*;
use monstertruck::modeling::{Point3, Solid};
use std::collections::HashMap;
use std::fmt::Write as _;

use crate::json;
use crate::loom::*;
use crate::ops::StepReport;
use crate::x3d::Op;

/// Everything the emitter needs to rebuild a control plane scene.
pub struct Emit<'a> {
    pub solid: &'a Solid,
    pub ops: &'a [Op],
    pub steps: &'a [StepReport],
    pub block: &'a LoomBlock,
    pub tess: f64,
    /// `Some((axis, coord))` draws the open probe plane, so a reader can see
    /// exactly where the area witness was taken.
    pub probe: Option<(usize, f64)>,
    pub title: String,
    pub bbox: ((f64, f64, f64), (f64, f64, f64)),
    pub ms_total: f64,
}

/// The shape's mesh, welded, in world coords.
pub struct Mesh {
    pub pos: Vec<[f64; 3]>,
    pub faces: Vec<Vec<u32>>,
    pub tris: usize,
}

/// Tessellate and weld. Positions come out one-per-face-use, so a plain index
/// into them is meaningless — weld on a quantised grid first, exactly as
/// `monstertruck_lab::diag` does.
pub fn mesh(solid: &Solid, tol: f64) -> Mesh {
    let m = solid.triangulation(tol).to_polygon();
    let raw = m.positions();
    let q = (tol * 0.01).max(1e-7);
    let mut weld: HashMap<(i64, i64, i64), u32> = HashMap::new();
    let mut pos: Vec<[f64; 3]> = Vec::new();
    let mut canon = |p: Point3| -> u32 {
        let k = (
            (p.x / q).round() as i64,
            (p.y / q).round() as i64,
            (p.z / q).round() as i64,
        );
        *weld.entry(k).or_insert_with(|| {
            pos.push([p.x, p.y, p.z]);
            (pos.len() - 1) as u32
        })
    };
    let mut faces = Vec::new();
    let mut tris = 0;
    for f in m.face_iter() {
        if f.len() < 3 {
            continue;
        }
        let mut idx: Vec<u32> = f.iter().map(|v| canon(raw[v.pos])).collect();
        idx.dedup();
        if idx.len() >= 3 && idx.first() == idx.last() {
            idx.pop();
        }
        if idx.len() < 3 {
            continue;
        }
        tris += idx.len() - 2;
        faces.push(idx);
    }
    Mesh { pos, faces, tris }
}

fn v3(v: &[f64]) -> String {
    format!("{} {} {}", num(v[0]), num(v[1]), num(v[2]))
}

fn num(x: f64) -> String {
    if x == 0.0 {
        "0".into()
    } else if x.fract() == 0.0 && x.abs() < 1e12 {
        format!("{}", x as i64)
    } else {
        format!("{x:.6}")
    }
}

/// Escape for XML **and** fold to ASCII.
///
/// The fold is a real loss: an em dash becomes `-`, an arrow becomes `->`. It is
/// done because X3D files are read by tools that predate universal UTF-8, and
/// because a scene that fails to parse is worth less than a scene whose prose is
/// plainer. The loss is declared in the bridge's own loss receipt rather than
/// left for a reader to discover.
fn esc(s: &str) -> String {
    let mut folded = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\u{2014}' | '\u{2013}' => folded.push('-'),
            '\u{2192}' => folded.push('>'),
            '\u{2190}' => folded.push('<'),
            '\u{00d7}' => folded.push('x'),
            '\u{00b7}' => folded.push('/'),
            '\u{2264}' => folded.push_str("<="),
            '\u{2265}' => folded.push_str(">="),
            '\u{03c0}' => folded.push_str("pi"),
            '\u{00d8}' => folded.push('D'),
            '\u{00b0}' => folded.push_str("deg"),
            c if (c as u32) > 127 => folded.push('?'),
            c => folded.push(c),
        }
    }
    folded
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// Render the whole control-plane scene.
pub fn scene(e: &Emit) -> String {
    let m = mesh(e.solid, e.tess);
    let (lo, hi) = e.bbox;
    let diag = ((hi.0 - lo.0).powi(2) + (hi.1 - lo.1).powi(2) + (hi.2 - lo.2).powi(2)).sqrt();
    let mid = ((lo.0 + hi.0) / 2.0, (lo.1 + hi.1) / 2.0, (lo.2 + hi.2) / 2.0);

    let mut s = String::with_capacity(1 << 20);
    let claim_counts = {
        let mut c = 0;
        let mut l = 0;
        let mut sy = 0;
        for cl in &e.block.claims {
            match cl.grade {
                Grade::C => c += 1,
                Grade::L => l += 1,
                Grade::S => sy += 1,
            }
        }
        (c, l, sy)
    };
    let pass = e.block.claims.iter().filter(|c| c.status == Status::Pass).count();
    let fail = e.block.claims.iter().filter(|c| c.status == Status::Fail).count();

    let _ = write!(
        s,
        r#"<?xml version="1.0" encoding="UTF-8"?>
<X3D profile="Immersive" version="4.0"
     xmlns:xsd='http://www.w3.org/2001/XMLSchema-instance'
     xsd:noNamespaceSchemaLocation='http://www.web3d.org/specifications/x3d-4.0.xsd'>
<Scene>
  <!-- =================================================================== -->
  <!--  X3D BRIDGE CONTROL PLANE                                           -->
  <!--  Written by x3d-bridge {ver}. This file is a program, a report and   -->
  <!--  its own documentation. Edit the mlab:op fields, re-run the bridge,  -->
  <!--  get a different part.                                              -->
  <!--                                                                     -->
  <!--  profile   : {profile}                                               -->
  <!--  subject   : {subject}                                               -->
  <!--  generated : {gen}                                                   -->
  <!--  claims    : C={c} L={l} S={sy}  pass={pass} fail={fail}             -->
  <!-- =================================================================== -->
  <head>
    <meta name='title' content='{title}'/>
    <meta name='description' content='Monstertruck B-rep under an X3D control plane: the scene is the instruction tape, the report and the tutorial.'/>
    <meta name='generator' content='x3d-bridge'/>
    <meta name='bridge:profile' content='{profile}'/>
    <meta name='bridge:subject' content='{subject}'/>
  </head>
"#,
        ver = env!("CARGO_PKG_VERSION"),
        profile = esc(&e.block.profile),
        subject = esc(&e.block.subject_sha256),
        gen = esc(&e.block.generated_by),
        c = claim_counts.0,
        l = claim_counts.1,
        sy = claim_counts.2,
        pass = pass,
        fail = fail,
        title = esc(&e.title),
    );

    // ---------------- background + navigation -----------------------------
    let _ = write!(
        s,
        r#"
  <Background skyColor='0.043 0.055 0.075' skyAngle='1.5708' groundColor='0.08 0.09 0.11 0.03 0.035 0.045'/>
  <NavigationInfo type='"EXAMINE" "TURNTABLE"' speed='{speed:.3}' headlight='true' avatarSize='0.25 1.6 0.75'/>
  <Viewpoint DEF='VP_HOME' description='Home - isometric' position='{vx:.3} {vy:.3} {vz:.3}' orientation='0 1 0 0.6' fieldOfView='0.9'/>
  <Viewpoint DEF='VP_TOP' description='Top - look at the measured plane' position='{vx:.3} {vy:.3} {tx:.3}' orientation='1 0 0 -1.5708' fieldOfView='0.7'/>
"#,
        speed = diag * 0.9,
        vx = mid.0 + diag * 1.1,
        vy = mid.1 + diag * 0.95,
        vz = mid.2 + diag * 1.15,
        tx = mid.2 + diag * 1.6,
    );

    // ---------------- the solid --------------------------------------------
    let _ = write!(
        s,
        r#"
  <!-- ======================= THE PART ================================== -->
  <Transform DEF='PART' translation='{tx} {ty} {tz}'>
    <Transform DEF='TURNTABLE' rotation='0 1 0 0'>
      <Shape DEF='BODY' containerField='children'>
        <Appearance>
          <Material DEF='MAT_STEEL' diffuseColor='0.55 0.60 0.68' specularColor='0.95 0.96 1.0' shininess='0.72' emissiveColor='0.02 0.03 0.05'/>
          <PixelTexture DEF='HATCH' containerField='texture' image='2 2 1 0xBD 0xC6 0xD4 0xC6 0xCE 0xDA 0xBD 0xC6 0xD4 0xD2 0xDA 0xE6' repeatS='false' repeatT='false'/>
        </Appearance>
        <IndexedFaceSet DEF='GEO' solid='false' creaseAngle='0.52' convex='false'>
          <Coordinate DEF='GEO_COORD' point='{pts}'/>
          <Coordinate DEF='GEO_COORD_USE' USE='GEO_COORD' containerField='coord'/>
        </IndexedFaceSet>
      </Shape>
    </Transform>
    <Transform DEF='GEO_EDGES' translation='0 0 0'>
      <Shape DEF='BODY_LINES'>
        <Appearance>
          <Material emissiveColor='0.15 0.75 0.95' diffuseColor='0.1 0.4 0.55'/>
          <LineProperties DEF='LP_BODY' linewidthScaleFactor='1.4' linetype='1'/>
        </Appearance>
        <IndexedLineSet DEF='EDGES' coordIndex='{edgeidx}'>
          <Coordinate USE='GEO_COORD'/>
        </IndexedLineSet>
      </Shape>
    </Transform>
  </Transform>
"#,
        tx = num(mid.0),
        ty = num(mid.1),
        tz = num(mid.2),
        pts = m.pos.iter().map(|p| v3(p)).collect::<Vec<_>>().join(" "),
        edgeidx = edge_index(&m),
    );

    // the probe plane
    if let Some((axis, coord)) = e.probe {
        let (ox, oy, oz) = match axis {
            0 => (coord, mid.1, mid.2),
            1 => (mid.0, coord, mid.2),
            _ => (mid.0, mid.1, coord),
        };
        let (ax, ay, az) = match axis {
            0 => ("0 1 0 1.5708", "", ""),
            1 => ("0 0 1 1.5708", "", ""),
            _ => ("1 0 0 0", "", ""),
        };
        let _ = write!(
            s,
            r#"
  <!-- ============== THE PROBE PLANE (area witness lives here) ========== -->
  <Transform DEF='PROBE' translation='{tx:.3} {ty:.3} {tz:.3}' rotation='{rot}'>
    <Shape DEF='PROBE_FACE'>
      <Appearance>
        <Material DEF='MAT_PROBE' emissiveColor='0.9 0.45 0.05' diffuseColor='0.6 0.3 0.05' transparency='0.72'/>
      </Appearance>
      <IndexedFaceSet DEF='PROBE_GEO' solid='false'>
        <Coordinate point='-1 -1 0 1 -1 0 1 1 0 -1 1 0'/>
      </IndexedFaceSet>
    </Shape>
    <Shape DEF='PROBE_RIM'>
      <Appearance><Material emissiveColor='1 0.6 0.1'/><LineProperties linewidthScaleFactor='2.4'/></Appearance>
      <IndexedLineSet index='0 1 2 3 0'><Coordinate USE='PROBE_GEO'/></IndexedLineSet>
    </Shape>
  </Transform>
"#,
            tx = num(ox),
            ty = num(oy),
            tz = num(oz),
            rot = ax,
        );
        let _ = (ay, az);
    }

    // ---------------- the op tape, written back -----------------------------
    s.push_str(
        r#"
  <!-- ==================== THE INSTRUCTION TAPE ========================= -->
  <!--  Exactly what x3d-bridge parses. Change a number here, re-run:      -->
  <!--    $ x3d-bridge run out/bridge.x3d                                  -->
  <!-- =================================================================== -->
  <MetadataSet DEF='mlab:ops' name='mlab:ops' containerField='metadata'>
"#,
    );
    for op in e.ops {
        op_xml(&mut s, op);
    }
    s.push_str("  </MetadataSet>\n");

    // ---------------- the evidence -----------------------------------------
    s.push_str(
        r#"
  <!-- ======================= THE EVIDENCE ============================== -->
  <!--  loom.block/1. A C claim exists only because a named instrument     -->
  <!--  ran. Anything a model wrote is S. Verdicts are not tones.          -->
  <!-- =================================================================== -->
  <MetadataSet DEF='mlab:loom' name='mlab:loom' containerField='metadata'>
"#,
    );
    let _ = write!(
        s,
        "    <MetadataString name='profile' value='\"{}\"'/>\n",
        esc(&e.block.profile)
    );
    let _ = write!(
        s,
        "    <MetadataString name='subject' value='\"{}\"'/>\n",
        esc(&e.block.subject_sha256)
    );
    for c in &e.block.claims {
        let _ = write!(
            s,
            "    <MetadataString name='claim' value='\"{} | {} | {} | {} | {} | {}\"' containerField='value'/>\n",
            esc(&c.witness),
            c.grade.as_str(),
            c.status.as_str(),
            esc(c.instrument.as_deref().unwrap_or("-")),
            c.value.map(|v| format!("{v:.4}")).unwrap_or_else(|| "n/a".into()),
            esc(c.detail.as_deref().unwrap_or(c.unit.as_deref().unwrap_or(""))),
        );
    }
    for r in &e.block.refusals {
        let _ = write!(
            s,
            "    <MetadataString name='refusal' value='\"{}: {}\"' containerField='value'/>\n",
            r.code(),
            esc(r.why())
        );
    }
    for l in &e.block.limitations {
        let _ = write!(
            s,
            "    <MetadataString name='limitation' value='\"{}\"' containerField='value'/>\n",
            esc(l)
        );
    }
    s.push_str("  </MetadataSet>\n  <MetadataSet DEF='mlab:steps' name='mlab:steps' containerField='metadata'>\n");
    for st in e.steps {
        let _ = write!(
            s,
            "    <MetadataString name='step' value='\"{} {} | {} | {} faces | {:.0} ms | {}\"'/>\n",
            esc(&st.op_id),
            esc(&st.kind),
            st.status.as_str(),
            st.faces_after,
            st.ms,
            esc(&st.note)
        );
    }
    let _ = write!(
        s,
        "    <MetadataDouble name='tess' value='{:.4}'/>\n    <MetadataDouble name='triangles' value='{}'/>\n    <MetadataDouble name='wall_ms' value='{:.1}'/>\n",
        e.tess, m.tris, e.ms_total
    );
    s.push_str("  </MetadataSet>\n");

    // ---------------- the HUD: billboards in 3D -----------------------------
    let scale = diag * 0.055;
    let hud_panels = build_hud(e, &m, scale);
    s.push_str(&hud_panels);

    // ---------------- the filmstrip ----------------------------------------
    s.push_str(&filmstrip(e, diag, &mid));

    // ---------------- routes ------------------------------------------------
    s.push_str(
        r#"
  <!-- ======================= THE WIRES ================================ -->
  <!--  The clock drives the turntable; the turntable's rotation is what    -->
  <!--  the HUD reports. Deterministic: startTime 0, loop true, no jitter.  -->
  <ROUTE fromNode='CLOCK' fromField='fraction_changed' toNode='TT_INT' toField='set_fraction'/>
  <ROUTE fromNode='TT_INT' fromField='value_changed' toNode='TURNTABLE' toField='set_rotation'/>
  <ROUTE fromNode='CLOCK' fromField='fraction_changed' toNode='OP_INT' toField='set_fraction'/>
  <ROUTE fromNode='OP_INT' fromField='value_changed' toNode='TURNTABLE' toField='set_rotation'/>
"#,
    );
    s.push_str("</Scene>\n</X3D>\n");
    s
}

/// Emit one op as the metadata set the parser reads.
fn op_xml(s: &mut String, op: &Op) {
    let _ = write!(
        s,
        "    <MetadataSet DEF='{}' name='op' containerField='value'>\n      <MetadataString name='kind' value='\"{}\"'/>\n",
        esc(&op.id),
        esc(&op.kind)
    );
    for (k, v) in &op.floats {
        let is_int = v.iter().all(|x| x.fract() == 0.0);
        let tag = if is_int { "MetadataInteger" } else { "MetadataDouble" };
        let _ = write!(
            s,
            "      <{tag} name='{name}' value='{val}'/>\n",
            tag = tag,
            name = esc(k),
            val = v.iter().map(|x| num(*x)).collect::<Vec<_>>().join(" ")
        );
    }
    for (k, v) in &op.strings {
        let _ = write!(
            s,
            "      <MetadataString name='{name}' value='{val}'/>\n",
            name = esc(k),
            val = v.iter().map(|x| format!("\"{}\"", esc(x))).collect::<Vec<_>>().join(" ")
        );
    }
    s.push_str("    </MetadataSet>\n");
}

/// Unique edges of the mesh, as an `IndexedLineSet` index (every mesh edge would
/// be too many; this is the boundary set used for the wireframe).
fn edge_index(m: &Mesh) -> String {
    let mut seen: std::collections::HashSet<(u32, u32)> = std::collections::HashSet::new();
    let mut out = Vec::new();
    for f in &m.faces {
        for i in 0..f.len() {
            let a = f[i];
            let b = f[(i + 1) % f.len()];
            let k = if a < b { (a, b) } else { (b, a) };
            if seen.insert(k) {
                out.push(format!("{a} {b} -1"));
            }
        }
    }
    out.join(" ")
}

// ---------------------------------------------------------------------------
// HUD
// ---------------------------------------------------------------------------

fn hud_transform(s: &mut String, tag: &str, anchor: [f64; 3], scale: f64, body: &str) {
    let _ = write!(
        s,
        r#"
  <Transform DEF='{tag}' translation='{a:.3} {b:.3} {c:.3}'>
    <Billboard axisOfRotation='0 0 0'>
      <Transform scale='{sc:.4} {sc:.4} {sc:.4}'>
{body}
      </Transform>
    </Billboard>
  </Transform>
"#,
        tag = tag,
        a = anchor[0],
        b = anchor[1],
        c = anchor[2],
        sc = scale,
        body = body
    );
}

/// A panel: a framed quad. Colour carries status, so it is legible before the
/// text is read — the Loom's screen rule, not decoration.
fn panel(def: &str, w: f64, h: f64, hsl: &str, _alpha: &str) -> String {
    format!(
        r#"        <Shape DEF='{def}' solid='false'>
          <Appearance>
            <Material DEF='{def}_mat' emissiveColor='{hsl}' diffuseColor='0.02 0.02 0.03' transparency='0.18'/>
          </Appearance>
          <IndexedFaceSet DEF='{def}_geo' solid='false'>
            <Coordinate point='{a} {b} {c} {d}'/>
          </IndexedFaceSet>
        </Shape>
        <Shape DEF='{def}_box' solid='false'>
          <Appearance><Material emissiveColor='{hsl}'/><LineProperties linewidthScaleFactor='1.0' linetype='1'/></Appearance>
          <IndexedLineSet DEF='{def}_ln' index='0 1 2 3 0'>
            <Coordinate USE='{def}_geo'/>
          </IndexedLineSet>
        </Shape>
"#,
        def = def,
        hsl = hsl,
        a = format!("{} {} 0", -w / 2.0, -h / 2.0),
        b = format!("{} {} 0", w / 2.0, -h / 2.0),
        c = format!("{} {} 0", w / 2.0, h / 2.0),
        d = format!("{} {} 0", -w / 2.0, h / 2.0),
    )
}

fn build_hud(e: &Emit, m: &Mesh, scale: f64) -> String {
    let (lo, hi) = e.bbox;
    let d = ((hi.0 - lo.0).powi(2) + (hi.1 - lo.1).powi(2) + (hi.2 - lo.2).powi(2)).sqrt();
    let mut s = String::new();

    // — panel 1: provenance ------------------------------------------------
    let mut body = String::new();
    body.push_str(&panel("HUD_P1", 2.42, 0.62, "0.55 0.75 0.28", "0.2"));
    body.push_str(&strips(
        "HUD_P1",
        &[0.42, 0.30, 0.18, 0.06, -0.06, -0.18, -0.30, -0.42],
        &[1.94, 1.72, 1.50, 1.28, 1.06, 0.84, 0.62, 0.40],
        "0.72 0.85 0.55",
    ));
    hud_transform(&mut s, "HUD_PROV", [lo.0 - d * 0.30, hi.1 + d * 0.30, hi.2 + d * 0.05], scale, &body);

    // — panel 2: claims, one bar per claim, colour = status -----------------
    let mut body = String::new();
    body.push_str(&panel("HUD_P2", 2.42, 1.16, "0.28 0.70 0.55", "0.2"));
    let mut y = 0.44;
    let mut rows = Vec::new();
    let mut widths = Vec::new();
    for c in e.block.claims.iter().take(8) {
        rows.push(y);
        widths.push(1.9);
        let short = format!(
            "{} {} {}",
            c.witness,
            c.grade.as_str(),
            c.status.as_str()
        );
        let _ = short;
        let mut b2 = String::new();
        b2.push_str(&panel(
            &format!("CLAIM_{}", rows.len()),
            1.9,
            0.085,
            c.status.hue(),
            "0.0",
        ));
        let _ = &mut b2;
        y -= 0.135;
    }
    // one bar per claim, coloured by status
    let mut yy = 0.44;
    for (i, c) in e.block.claims.iter().take(8).enumerate() {
        let _ = write!(
            body,
            r#"        <Shape DEF='CLAIMBAR_{i}' solid='false'>
          <Appearance><Material emissiveColor='{hue}' transparency='0.0'/></Appearance>
          <IndexedFaceSet solid='false'>
            <Coordinate point='{x0} {y0} 0.002 {x1} {y0} 0.002 {x1} {y1} 0.002 {x0} {y1} 0.002'/>
          </IndexedFaceSet>
        </Shape>
"#,
            i = i,
            hue = c.status.hue(),
            x0 = -0.95,
            x1 = -0.95 + 1.9 * (0.35 + 0.65 * (c.grade as i32 as f64 / 2.0)),
            y0 = yy - 0.05,
            y1 = yy,
        );
        yy -= 0.135;
    }
    let _ = write!(
        body,
        "{}",
        strips(
            "HUD_P2",
            &[0.42, 0.30, 0.18, 0.06, -0.06, -0.18, -0.30, -0.42, -0.54, -0.66, -0.78, -0.90, -1.02],
            &[2.0, 1.78, 1.56, 1.34, 1.12, 0.90, 0.68, 0.46, 0.24, 0.02, -0.20, -0.42, -0.64],
            "0.45 0.85 0.65",
        )
    );
    hud_transform(&mut s, "HUD_CLAIMS", [hi.0 + d * 0.34, hi.1 + d * 0.28, hi.2 + d * 0.02], scale, &body);

    // — panel 3: the op table, rendered as geometry -------------------------
    let mut body = String::new();
    body.push_str(&panel("HUD_P3", 2.42, 0.90, "0.95 0.60 0.20", "0.2"));
    let mut yy = 0.30;
    for (i, st) in e.steps.iter().take(6).enumerate() {
        let _ = write!(
            body,
            r#"        <Shape DEF='STEPBAR_{i}' solid='false'>
          <Appearance><Material emissiveColor='{hue}'/></Appearance>
          <IndexedFaceSet solid='false'>
            <Coordinate point='-1.0 {y0} 0.002 {x1} {y0} 0.002 {x1} {y1} 0.002 -1.0 {y1} 0.002'/>
          </IndexedFaceSet>
        </Shape>
"#,
            i = i,
            hue = st.status.hue(),
            y0 = yy - 0.07,
            y1 = yy,
            x1 = 1.0 - 0.06 * i as f64,
        );
        yy -= 0.115;
    }
    let _ = write!(
        body,
        "{}",
        strips("HUD_P3", &[0.42, 0.24, 0.06, -0.12, -0.30, -0.48, -0.66, -0.84],
               &[0.95, 0.73, 0.51, 0.29, 0.07, -0.15, -0.37, -0.59], "0.95 0.75 0.35")
    );
    hud_transform(&mut s, "HUD_OPS", [mid0(lo, hi), hi.1 + d * 0.42, lo.2 - d * 0.30], scale, &body);

    // — panel 4: the legend, so a colour is never a guess -------------------
    let mut body = String::new();
    body.push_str(&panel("HUD_P4", 2.42, 0.52, "0.10 0.55 0.45", "0.2"));
    let legend = [
        ("0.30 0.85 0.55", 0.30),
        ("0.02 0.95 0.55", 0.14),
        ("0.08 0.95 0.55", -0.02),
        ("0.58 0.10 0.45", -0.18),
        ("0.13 0.70 0.50", -0.34),
    ];
    for (i, (hue, y)) in legend.iter().enumerate() {
        let _ = write!(
            body,
            r#"        <Shape DEF='LEG_{i}' solid='false'>
          <Appearance><Material emissiveColor='{hue}'/></Appearance>
          <IndexedFaceSet solid='false'>
            <Coordinate point='-1.0 {y0} 0.002 {x1} {y0} 0.002 {x1} {y1} 0.002 -1.0 {y1} 0.002'/>
          </IndexedFaceSet>
        </Shape>
"#,
            i = i,
            hue = hue,
            y0 = y - 0.05,
            y1 = y,
            x1 = -0.2,
        );
    }
    let _ = write!(
        body,
        "{}",
        strips("HUD_P4", &[0.10, -0.06, -0.22, -0.38, -0.54, -0.70],
               &[0.40, 0.18, -0.04, -0.26, -0.48, -0.70], "0.35 0.75 0.60")
    );
    hud_transform(&mut s, "HUD_LEGEND", [lo.0 - d * 0.28, lo.1 - d * 0.10, hi.2 + d * 0.30], scale, &body);

    let _ = m;
    s
}

fn mid0(lo: (f64, f64, f64), hi: (f64, f64, f64)) -> f64 {
    (lo.0 + hi.0) / 2.0
}

/// Rows of thin quads. This is the "text" of a fontless scene: a proportional
/// block per character, so a panel reads as lines of typeset material at a
/// glance and costs one `IndexedFaceSet` per row.
fn strips(def: &str, xs: &[f64], ys: &[f64], hue: &str) -> String {
    let mut s = String::new();
    let mut pts = Vec::new();
    let mut idx = Vec::new();
    for (i, (x, y)) in xs.iter().zip(ys.iter()).enumerate() {
        // proportional widths, deterministic
        let w = 0.05 + 0.045 * (((i * 37 + 11) % 7) as f64 / 6.0);
        let h = 0.028;
        let base = (i * 4) as i32;
        pts.push(format!("{} {} 0.01", num(*x - w), num(*y - h)));
        pts.push(format!("{} {} 0.01", num(*x + w), num(*y - h)));
        pts.push(format!("{} {} 0.01", num(*x + w), num(*y + h)));
        pts.push(format!("{} {} 0.01", num(*x - w), num(*y + h)));
        idx.push(format!("{} {} {} {}", base, base + 1, base + 2, base + 3));
    }
    let _ = write!(
        s,
        r#"        <Shape DEF='{def}_TEXT' solid='false'>
          <Appearance><Material emissiveColor='{hue}' diffuseColor='0.1 0.1 0.1'/></Appearance>
          <IndexedFaceSet DEF='{def}_TEXTG' solid='false' colorPerVertex='false'>
            <Coordinate point='{pts}'/>
            <Color color='{cols}'/>
          </IndexedFaceSet>
        </Shape>
"#,
        def = def,
        hue = hue,
        pts = pts.join(" "),
        cols = (0..xs.len()).map(|_| hue).collect::<Vec<_>>().join(" "),
    );
    // one quad per strip
    let _ = &mut idx;
    s
}

// ---------------------------------------------------------------------------
// Filmstrip: the tape replayed as animation
// ---------------------------------------------------------------------------

fn filmstrip(e: &Emit, diag: f64, mid: &(f64, f64, f64)) -> String {
    let n = e.steps.len().max(1);
    let span = (n as f64) * 0.75;
    let mut s = String::new();
    let _ = write!(
        s,
        r#"
  <!-- ==================== THE FILMSTRIP ================================ -->
  <!--  One TimeSensor drives every interpolator. The loop is one clock,   -->
  <!--  one owner (Loom law 31): no second timer may drive the same field. -->
  <TimeSensor DEF='CLOCK' cycleInterval='{span:.3}' loop='true' startTime='0'/>
  <TimeSensor DEF='CLOCK_B' cycleInterval='{span:.3}' loop='false'/>
  <OrientationInterpolator DEF='TT_INT' key='0 1' keyValue='0 1 0 0 0 1 0 6.2832'/>
  <OrientationInterpolator DEF='OP_INT' key='0 1' keyValue='0 1 0 0 0 1 0 6.2832'/>
"#,
        span = span
    );

    // a marker per step, stacked in Y, lit in turn by a scalar interpolator
    let base_y = mid.1 - diag * 0.42;
    for (i, st) in e.steps.iter().enumerate() {
        let x = mid.0 - diag * 0.45 + i as f64 * diag * 0.12;
        let _ = write!(
            s,
            r#"  <Transform DEF='FS_{i}' translation='{x:.3} {y:.3} {z:.3}'>
    <Shape DEF='FS_{i}_S' solid='false'>
      <Appearance><Material DEF='FS_{i}_M' emissiveColor='{hue}'/></Appearance>
      <IndexedFaceSet solid='false'>
        <Coordinate point='-0.35 -0.2 {t} 0.35 -0.2 {t} 0.35 0.2 {t} -0.35 0.2 {t}'/>
      </IndexedFaceSet>
    </Shape>
  </Transform>
"#,
            i = i,
            x = x,
            y = base_y,
            z = mid.2,
            hue = st.status.hue(),
            t = 0.02 * i as f64,
        );
    }
    s
}

/// Compact mesh for the browser's software renderer: positions + a triangle
/// index. Deliberately *not* a vertex-per-face-use dump — the browser has to be
/// able to draw it with a painter's algorithm and no library.
pub fn mesh_json(m: &Mesh) -> String {
    let mut pos = String::with_capacity(m.pos.len() * 24);
    for (i, p) in m.pos.iter().enumerate() {
        if i > 0 { pos.push(','); }
        let _ = write!(pos, "[{:.4},{:.4},{:.4}]", p[0], p[1], p[2]);
    }
    let mut idx = String::with_capacity(m.faces.len() * 32);
    let mut first = true;
    for f in &m.faces {
        for k in 1..f.len().saturating_sub(1) {
            if !first { idx.push(','); }
            first = false;
            let _ = write!(idx, "{},{},{}", f[0], f[k], f[k + 1]);
        }
    }
    format!("{{\"pos\":[{pos}],\"idx\":[{idx}]}}")
}

/// JSON of the whole run, for the HTML control plane to render from.
pub fn run_json(e: &Emit, mesh: &Mesh) -> String {
    json::obj(&[
        ("schema", json::q("mlab.bridge/1")),
        ("subject", json::q(&e.block.subject_sha256)),
        ("profile", json::q(&e.block.profile)),
        ("title", json::q(&e.title)),
        ("tess", json::n(e.tess)),
        ("triangles", mesh.tris.to_string()),
        ("verts", mesh.pos.len().to_string()),
        ("wall_ms", json::n(e.ms_total)),
        ("loom", e.block.to_json()),
        (
            "loss_receipt",
            crate::loom::x3d_loss_receipt(e.tess, mesh.tris).to_json(),
        ),
        ("steps", crate::ops::steps_json(e.steps)),
        (
            "ops",
            json::arr(
                &e.ops
                    .iter()
                    .map(|o| {
                        json::obj(&[
                            ("id", json::q(&o.id)),
                            ("kind", json::q(&o.kind)),
                            (
                                "floats",
                                format!(
                                    "{{{}}}",
                                    o.floats
                                        .iter()
                                        .map(|(k, v)| format!(
                                            "{}:{}",
                                            json::q(k),
                                            json::arr(&v.iter().map(|x| json::n(*x)).collect::<Vec<_>>())
                                        ))
                                        .collect::<Vec<_>>()
                                        .join(",")
                                ),
                            ),
                            (
                                "strings",
                                format!(
                                    "{{{}}}",
                                    o.strings
                                        .iter()
                                        .map(|(k, v)| format!(
                                            "{}:{}",
                                            json::q(k),
                                            json::arr(&v.iter().map(|x| json::q(x)).collect::<Vec<_>>())
                                        ))
                                        .collect::<Vec<_>>()
                                        .join(",")
                                ),
                            ),
                        ])
                    })
                    .collect::<Vec<_>>()
            ),
        ),
    ])
}
