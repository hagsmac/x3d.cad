//! # Export: three formats, three different lies
//!
//! | format | what survives | what is lost |
//! |---|---|---|
//! | STEP (AP214) | exact NURBS/analytic surfaces, topology, units | nothing geometrically — but it is the only *lossless* one |
//! | OBJ | triangles, groups, normals | every curve, every analytic surface |
//! | STL | triangles, nothing else | topology (you get a triangle soup with duplicate vertices) |
//!
//! **Hacker rule:** STEP is your source of truth. OBJ/STL are *renders*. Never
//! re-import an STL and expect to fillet it — you will be filleting a
//! triangulated approximation of the surface, and the kernel will spend its
//! tolerance budget recovering what it lost.
//!
//! Note that OBJ writes a mesh whose vertices are split per face-use, so the
//! same corner can appear twice. That is why [`crate::diag::measure`] counts
//! *half-edges* rather than reusing vertex indices.

use crate::kernel::*;
use std::io::Write;
use std::path::Path;

/// Result of any export: what actually hit the disk.
#[derive(Clone, Debug)]
pub struct Wrote {
    pub path: String,
    pub bytes: u64,
    pub triangles: usize,
    pub notes: Vec<String>,
}

impl std::fmt::Display for Wrote {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} ({} bytes, {} tris{})",
            self.path,
            self.bytes,
            self.triangles,
            if self.notes.is_empty() {
                String::new()
            } else {
                format!(", {}", self.notes.join("; "))
            }
        )
    }
}

/// Tessellate and write an OBJ. `tol` is a *chord tolerance in model units*.
pub fn write_obj(solid: &Solid, path: impl AsRef<Path>, tol: f64) -> Result<Wrote, String> {
    use monstertruck::meshing::prelude::*;
    let mesh = solid.triangulation(tol).to_polygon();
    let path = path.as_ref().to_path_buf();
    if let Some(dir) = path.parent() {
        if !dir.as_os_str().is_empty() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
    }
    let f = std::fs::File::create(&path).map_err(|e| e.to_string())?;
    monstertruck::mesh::obj::write(&mesh, f).map_err(|e| format!("{e:?}"))?;
    let bytes = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
    Ok(Wrote {
        path: path.display().to_string(),
        bytes,
        triangles: mesh.face_iter().count(),
        notes: vec![format!("tol={tol}")],
    })
}

/// Tessellate and write a binary STL.
pub fn write_stl(solid: &Solid, path: impl AsRef<Path>, tol: f64) -> Result<Wrote, String> {
    use monstertruck::mesh::stl::StlType;
    use monstertruck::meshing::prelude::*;
    let mesh = solid.triangulation(tol).to_polygon();
    let path = path.as_ref().to_path_buf();
    if let Some(dir) = path.parent() {
        if !dir.as_os_str().is_empty() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
    }
    let mut f = std::fs::File::create(&path).map_err(|e| e.to_string())?;
    monstertruck::mesh::stl::write(&mesh, &mut f, StlType::Binary).map_err(|e| format!("{e:?}"))?;
    f.flush().map_err(|e| e.to_string())?;
    let bytes = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
    Ok(Wrote {
        path: path.display().to_string(),
        bytes,
        triangles: mesh.face_iter().count(),
        notes: vec![format!("tol={tol}"), "binary".into()],
    })
}

/// Write STEP AP214 — the only export that keeps analytic surfaces exact.
///
/// The kernel's writer consumes a *compressed* (flattened, Arc-free) solid, so
/// call `compress()` first. The header schema is fixed to `AUTOMOTIVE_DESIGN`
/// by the kernel; only the human-facing fields are yours.
pub fn write_step(solid: &Solid, path: impl AsRef<Path>, name: &str) -> Result<Wrote, String> {
    use monstertruck::step::save::{CompleteStepDisplay, StepHeaderDescriptor, StepModel};
    let compressed = solid.compress();
    let text = CompleteStepDisplay::new(
        StepModel::from(&compressed),
        StepHeaderDescriptor {
            file_name: format!("{name}.step"),
            organization_system: "monstertruck-lab".to_owned(),
            ..Default::default()
        },
    )
    .to_string();
    let path = path.as_ref().to_path_buf();
    if let Some(dir) = path.parent() {
        if !dir.as_os_str().is_empty() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
    }
    std::fs::write(&path, text.as_bytes()).map_err(|e| e.to_string())?;
    let mut notes = Vec::new();
    if !text.starts_with("ISO-10303-21;") {
        notes.push("WARNING: header missing".to_string());
    }
    if !text.contains("MANIFOLD_SOLID_BREP") {
        notes.push("WARNING: no MANIFOLD_SOLID_BREP — solid topology may be a shell".to_string());
    }
    Ok(Wrote {
        path: path.display().to_string(),
        bytes: text.len() as u64,
        triangles: 0,
        notes,
    })
}

/// Write a quick-and-dirty dependency-free SVG of the solid's *silhouette*
/// projected onto the XY plane (all triangles, orthographic, no hidden-line
/// removal). Useful for spotting a part that came out inside-out or empty
/// without leaving the terminal — and it renders in any browser.
pub fn write_svg_projection(solid: &Solid, path: impl AsRef<Path>, tol: f64) -> Result<Wrote, String> {
    use monstertruck::meshing::prelude::*;
    let mesh = solid.triangulation(tol).to_polygon();
    let pos = mesh.positions();
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for p in pos {
        x0 = x0.min(p.x);
        y0 = y0.min(p.y);
        x1 = x1.max(p.x);
        y1 = y1.max(p.y);
    }
    let pad = 0.04 * (x1 - x0).max(y1 - y0).max(1e-9);
    let (x0, y0, x1, y1) = (x0 - pad, y0 - pad, x1 + pad, y1 + pad);
    let (w, h) = (x1 - x0, y1 - y0);
    let mut tris = 0usize;
    let mut body = String::new();
    for f in mesh.face_iter() {
        // split each polygon into a fan
        for k in 1..f.len().saturating_sub(1) {
            let a = pos[f[0].pos];
            let b = pos[f[k].pos];
            let c = pos[f[k + 1].pos];
            // shade by the z of the face normal, so depth reads at a glance
            let n = (b - a).cross(c - a);
            let shade = 0.35 + 0.55 * (n.normalize().z.abs());
            let col = (shade * 255.0) as u8;
            body.push_str(&format!(
                "<polygon points=\"{:.4},{:.4} {:.4},{:.4} {:.4},{:.4}\" fill=\"rgb({},{},{})\" stroke=\"none\"/>",
                a.x, h - (a.y - y0), b.x, h - (b.y - y0), c.x, h - (c.y - y0), col, (col as f32 * 0.82) as u8, (col as f32 * 0.6) as u8
            ));
            tris += 1;
        }
    }
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w:.3} {h:.3}\" width=\"900\" height=\"{ph}\">\
         <rect width=\"100%\" height=\"100%\" fill=\"#12161c\"/>{body}</svg>",
        w = w,
        h = h,
        ph = (900.0 * h / w).max(1.0),
        body = body
    );
    let path = path.as_ref().to_path_buf();
    if let Some(dir) = path.parent() {
        if !dir.as_os_str().is_empty() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
    }
    std::fs::write(&path, svg.as_bytes()).map_err(|e| e.to_string())?;
    Ok(Wrote {
        path: path.display().to_string(),
        bytes: svg.len() as u64,
        triangles: tris,
        notes: vec!["XY orthographic projection".into()],
    })
}
