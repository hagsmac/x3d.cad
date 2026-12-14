#!/usr/bin/env python3
"""
render.py — turn a monstertruck OBJ into a self-contained, interactive HTML
viewer (no network, no dependencies, no build step).

    python3 tools/render.py out/bracket.obj out/bracket.html

Why this exists: monstertruck can tessellate and write OBJ/STL/STEP, but it has
no headless renderer worth shipping. Everything you need is already in the OBJ —
positions, faces — so painter's-algorithm SVG + a little JS is enough to *see*
whether the B-rep survived, without pulling wgpu into a build box.

What it gives you:
  * drag to orbit, wheel to zoom (pure JS, ~60 lines)
  * flat shading from the true face normals of the tessellation
  * per-face colouring by normal direction, so you can count feature types
    (a hole rim reads as a distinct colour band)
  * a live triangle/vertex/facet count in the corner

The renderer is deliberately dumb: no backface culling, no z-buffer. Painter's
algorithm is fine for convex-ish parts and *hilariously wrong* for concave ones,
which is itself useful information about your model.
"""
import json
import math
import sys


def load_obj(path):
    verts = []
    faces = []
    with open(path, "r", errors="replace") as f:
        for line in f:
            if line.startswith("v "):
                p = line.split()
                verts.append((float(p[1]), float(p[2]), float(p[3])))
            elif line.startswith("f "):
                idx = []
                for tok in line.split()[1:]:
                    # obj indices are 1-based; tolerate v/vt/vn
                    i = int(tok.split("/")[0])
                    if i < 0:
                        i = len(verts) + i + 1
                    idx.append(i - 1)
                if len(idx) >= 3:
                    faces.append(idx)
    return verts, faces


def main():
    if len(sys.argv) < 3:
        print(__doc__)
        sys.exit(1)
    obj_path, html_path = sys.argv[1], sys.argv[2]
    verts, faces = load_obj(obj_path)
    if not verts:
        print(f"no vertices in {obj_path}")
        sys.exit(1)

    xs = [v[0] for v in verts]
    ys = [v[1] for v in verts]
    zs = [v[2] for v in verts]
    lo = (min(xs), min(ys), min(zs))
    hi = (max(xs), max(ys), max(zs))
    center = tuple((a + b) / 2 for a, b in zip(lo, hi))
    diag = math.dist(lo, hi) or 1.0

    # normalise into a unit-ish cube centred on the origin
    scale = 1.0 / diag
    v3 = [[(v[0] - center[0]) * scale, (v[1] - center[1]) * scale, (v[2] - center[2]) * scale] for v in verts]

    # precompute face normals for flat shading (page does the transform)
    fnormals = []
    for f in faces:
        a, b, c = v3[f[0]], v3[f[1]], v3[f[2]]
        u = [b[i] - a[i] for i in range(3)]
        w = [c[i] - a[i] for i in range(3)]
        n = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]]
        l = math.sqrt(sum(x * x for x in n)) or 1.0
        fnormals.append([x / l for x in n])

    payload = {
        "verts": [[round(x, 5) for x in v] for v in v3],
        "faces": faces,
        "normals": [[round(x, 3) for x in n] for n in fnormals],
        "counts": {"triangles": len(faces), "vertices": len(verts)},
        "bbox": {"lo": lo, "hi": hi},
    }

    html = HTML.replace("__PAYLOAD__", json.dumps(payload, separators=(",", ":")))
    html = html.replace("__NAME__", obj_path)
    with open(html_path, "w") as f:
        f.write(html)
    print(f"wrote {html_path}: {len(faces)} tris from {len(verts)} verts")


HTML = r"""<!DOCTYPE html>
<html><head><meta charset="utf-8"><title>__NAME__</title>
<style>
  html,body{margin:0;height:100%;background:#0d1117;color:#c9d1d9;
    font:12px/1.5 ui-monospace,SFMono-Regular,Menlo,monospace;overflow:hidden}
  canvas{display:block;width:100%;height:100%;cursor:grab}
  canvas:active{cursor:grabbing}
  #hud{position:fixed;left:12px;top:12px;pointer-events:none;
    background:rgba(13,17,23,.75);border:1px solid #21262d;border-radius:6px;padding:8px 10px}
  #hud b{color:#58a6ff}
  #hint{position:fixed;right:12px;bottom:12px;opacity:.5;text-align:right}
</style></head><body>
<canvas id="c"></canvas>
<div id="hud"></div>
<div id="hint">drag = orbit · wheel = zoom · shift+drag = pan</div>
<script>
const D = __PAYLOAD__;
const cv = document.getElementById('c'), ctx = cv.getContext('2d');
let yaw = -0.6, pitch = 0.45, zoom = 1.0, panx = 0, pany = 0;
let drag = null;

document.getElementById('hud').innerHTML =
  `<b>__NAME__</b><br>${D.counts.triangles} tris · ${D.counts.vertices} verts<br>` +
  `bbox ${D.bbox.lo.map(x=>x.toFixed(1)).join(' × ')} → ${D.bbox.hi.map(x=>x.toFixed(1)).join(' × ')}`;

function rot(p){
  // yaw about z-ish then pitch — good enough to read a mechanical part
  const cy=Math.cos(yaw), sy=Math.sin(yaw), cp=Math.cos(pitch), sp=Math.sin(pitch);
  let x = p[0]*cy - p[2]*sy;
  let z = p[0]*sy + p[2]*cy;
  let y = p[1]*cp - z*sp;
  let z2 = p[1]*sp + z*cp;
  return [x, y, z2];
}

function draw(){
  const W = cv.width, H = cv.height, S = Math.min(W, H) * 0.55 * zoom;
  ctx.clearRect(0,0,W,H);
  const roted = D.verts.map(rot);
  const pts = roted.map(p => [W/2 + p[0]*S + panx, H/2 - p[1]*S + pany]);
  const order = [];
  // painter's algorithm: sort by mean depth; also drop backfacing tris
  for (let i=0;i<D.faces.length;i++){
    const f = D.faces[i], n = D.normals[i];
    const rn = rot(n);
    if (rn[2] < -0.02) continue;                 // backface cull in view space
    const z = (roted[f[0]][2] + roted[f[1]][2] + roted[f[2]][2]) / 3;
    order.push([z, i, rn]);
  }
  order.sort((a,b)=>a[0]-b[0]);
  // a key light, plus a rim hint so coplanar patches separate visually
  const L = [0.35, 0.6, 0.7];
  for (const [_, i, rn] of order){
    const d = Math.max(0, rn[0]*L[0] + rn[1]*L[1] + rn[2]*L[2]);
    const sh = 0.22 + 0.78*d;
    // hue from the normal: this is the "feature type" channel
    const hue = 205 + 125*(0.5 + 0.5*rn[2]);
    const sat = 22 + 26*Math.abs(rn[1]);
    ctx.fillStyle = `hsl(${hue.toFixed(0)} ${sat.toFixed(0)}% ${(sh*62).toFixed(0)}%)`;
    const f = D.faces[i];
    ctx.beginPath();
    ctx.moveTo(pts[f[0]][0], pts[f[0]][1]);
    for (let k=1;k<f.length;k++) ctx.lineTo(pts[f[k]][0], pts[f[k]][1]);
    ctx.closePath(); ctx.fill();
    // hairline stroke kills the seams between coplanar triangles
    ctx.strokeStyle = ctx.fillStyle; ctx.lineWidth = 0.7; ctx.stroke();
  }
  requestAnimationFrame(()=>{});
}

function frame(){
  cv.width = cv.clientWidth * devicePixelRatio;
  cv.height = cv.clientHeight * devicePixelRatio;
  draw();
}

cv.addEventListener('pointerdown', e=>{ drag = {x:e.clientX,y:e.clientY, shift:e.shiftKey}; cv.setPointerCapture(e.pointerId); });
cv.addEventListener('pointerup', e=>{ drag = null; });
cv.addEventListener('pointermove', e=>{
  if(!drag) return;
  const dx = e.clientX-drag.x, dy = e.clientY-drag.y;
  drag.x = e.clientX; drag.y = e.clientY;
  if (drag.shift){ panx += dx; pany += dy; }
  else { yaw += dx*0.008; pitch = Math.max(-1.5, Math.min(1.5, pitch + dy*0.008)); }
  draw();
});
cv.addEventListener('wheel', e=>{ e.preventDefault(); zoom *= Math.exp(-e.deltaY*0.001); draw(); }, {passive:false});
addEventListener('resize', frame);
frame();
</script></body></html>
"""

if __name__ == "__main__":
    main()
