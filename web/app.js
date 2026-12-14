"use strict";
/* X3D·CAD Keystone: one offline page. Every number on it was written by pipeline/hub.py; the page computes
   presentation only (colours, layout, projection). Strings from data go through esc() or textContent. */
const D = JSON.parse(document.getElementById("data").textContent);
const $ = (s, r = document) => r.querySelector(s);
const esc = s => String(s ?? "").replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
const fmt = (x, d = 2) => x == null || !isFinite(x) ? "—" : Math.abs(x) >= 1e5 ? x.toExponential(2) : (+x).toFixed(d);
const PAL = ["#9aa6b2", "#ffb547", "#38d9f5", "#e05cff", "#3ee38a", "#ff4d6a", "#f2cf63", "#8d7bff", "#4c8dff"];
const STC = { bound: "#3ee38a", rebound: "#ffb547", phantom: "#e05cff", misbound: "#ff7a45", missing: "#ff4d6a", pass: "#3ee38a", fail: "#ff4d6a", not_run: "#56657a" };
const hex = h => [parseInt(h.slice(1, 3), 16) / 255, parseInt(h.slice(3, 5), 16) / 255, parseInt(h.slice(5, 7), 16) / 255];
function turbo(x) {
  x = Math.min(1, Math.max(0, x)); const v = [1, x, x * x, x * x * x], w = [v[2] * v[2], v[3] * v[2]];
  const d4 = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
  return [d4(v, [0.13572138, 4.6153926, -42.66032258, 132.13108234]) + w[0] * -152.94239396 + w[1] * 59.28637943,
  d4(v, [0.09140261, 2.19418839, 4.84296658, -14.18503333]) + w[0] * 4.27729857 + w[1] * 2.82956604,
  d4(v, [0.1066733, 12.64194608, -60.58204836, 110.36276771]) + w[0] * -89.90310912 + w[1] * 27.34824973].map(c => Math.min(1, Math.max(0, c)));
}
const css = a => `rgb(${a.map(c => Math.round(c * 255)).join(",")})`;

/* ------------------------------------------------------------------ state */
const S = { spec: "bracket", lens: "eng", mode: "thread", sel: -1, hover: -1, selOp: null, step: 1e9, playing: false,
  clipAxis: -1, clipV: 0.5, explode: false, t0: performance.now(), deform: 0 };
const isWall = () => S.spec === "wall";
const A = () => isWall() ? D.wall : D.specimens[S.spec];
const opsOf = a => a.ops ? a.ops.map(o => o.id) : [];
const MODES = {
  part: [["feature", "FEATURE"], ["thread", "THREAD"], ["probes", "REALIZED?"], ["stress", "STRESS"], ["carrier", "CARRIER"], ["xray", "X-RAY"]],
  wall: [["ifc", "IFC CLASS"], ["xray", "X-RAY"]],
};

/* ------------------------------------------------------------------ math */
const M4 = {
  persp(f, a, n, fr) { const t = 1 / Math.tan(f / 2); return [t / a, 0, 0, 0, 0, t, 0, 0, 0, 0, (fr + n) / (n - fr), -1, 0, 0, 2 * fr * n / (n - fr), 0]; },
  look(e, c, u) {
    const z = norm(sub(e, c)), x = norm(cross(u, z)), y = cross(z, x);
    return [x[0], y[0], z[0], 0, x[1], y[1], z[1], 0, x[2], y[2], z[2], 0, -dot(x, e), -dot(y, e), -dot(z, e), 1];
  },
  mul(a, b) { const o = new Array(16).fill(0); for (let i = 0; i < 4; i++) for (let j = 0; j < 4; j++) for (let k = 0; k < 4; k++) o[j * 4 + i] += a[k * 4 + i] * b[j * 4 + k]; return o; },
};
function sub(a, b) { return [a[0] - b[0], a[1] - b[1], a[2] - b[2]]; }
function add(a, b) { return [a[0] + b[0], a[1] + b[1], a[2] + b[2]]; }
function scl(a, s) { return [a[0] * s, a[1] * s, a[2] * s]; }
function dot(a, b) { return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]; }
function cross(a, b) { return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]; }
function norm(a) { const l = Math.hypot(...a) || 1; return [a[0] / l, a[1] / l, a[2] / l]; }

/* ------------------------------------------------------------------ GL */
const cv = $("#gl"), ov = $("#ov"), g2 = ov.getContext("2d");
const gl = cv.getContext("webgl2", { antialias: true, alpha: false, preserveDrawingBuffer: false });
const cam = { yaw: -0.85, pitch: 0.55, dist: 200, target: [0, 0, 0], fov: 0.62 };
let VP = null, EYE = [0, 0, 0];

function sh(type, src) { const s = gl.createShader(type); gl.shaderSource(s, src); gl.compileShader(s); if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s)); return s; }
function prog(vs, fs) { const p = gl.createProgram(); gl.attachShader(p, sh(gl.VERTEX_SHADER, vs)); gl.attachShader(p, sh(gl.FRAGMENT_SHADER, fs)); gl.linkProgram(p); if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p)); return p; }

const VS = `#version 300 es
in vec3 aPos; in vec3 aNor; in float aFace; in float aVm; in vec3 aDisp;
uniform mat4 uVP; uniform sampler2D uFT; uniform float uDef;
out vec3 vPos; out vec3 vNor; out float vVm; flat out int vFace; flat out vec4 vCol; flat out vec4 vFx;
void main(){
  int f = int(aFace + 0.5);
  vCol = texelFetch(uFT, ivec2(f, 0), 0);
  vFx = texelFetch(uFT, ivec2(f, 1), 0);
  vec3 p = aPos + vFx.xyz + aDisp * uDef;
  vPos = p; vNor = aNor; vVm = aVm; vFace = f;
  gl_Position = uVP * vec4(p, 1.0);
}`;
const FS = `#version 300 es
precision highp float;
in vec3 vPos; in vec3 vNor; in float vVm; flat in int vFace; flat in vec4 vCol; flat in vec4 vFx;
uniform vec3 uEye; uniform int uMode; uniform float uVmMax; uniform vec4 uClip; uniform int uSel; uniform int uHov;
uniform float uTime; uniform int uPass; uniform int uPick;
out vec4 o;
vec3 turbo(float x){ x=clamp(x,0.,1.); vec4 v=vec4(1.,x,x*x,x*x*x); vec2 w=v.zw*v.z;
  return clamp(vec3(dot(v,vec4(.13572138,4.6153926,-42.66032258,132.13108234))+dot(w,vec2(-152.94239396,59.28637943)),
  dot(v,vec4(.09140261,2.19418839,4.84296658,-14.18503333))+dot(w,vec2(4.27729857,2.82956604)),
  dot(v,vec4(.1066733,12.64194608,-60.58204836,110.36276771))+dot(w,vec2(-89.90310912,27.34824973))),0.,1.); }
void main(){
  if (uClip.w > 0.5) { float c = uClip.x < 0.5 ? vPos.x : uClip.x < 1.5 ? vPos.y : vPos.z; if (c > uClip.y) discard; }
  float a = vCol.a;
  if (a < 0.01) discard;
  if (uPick == 1) { int f = vFace + 1; o = vec4(float(f & 255) / 255., float((f >> 8) & 255) / 255., 0., 1.); return; }
  if (uPass == 0 && a < 0.99) discard;
  if (uPass == 1 && a >= 0.99) discard;
  vec3 N = normalize(vNor); vec3 V = normalize(uEye - vPos);
  bool back = !gl_FrontFacing;
  if (back) N = -N;
  vec3 base = uMode == 3 ? turbo(vVm / uVmMax) : vCol.rgb;
  // studio lighting: key, fill, sky/ground hemisphere, fresnel rim, environment stripes for a machined-metal read
  vec3 L1 = normalize(vec3(0.55, -0.45, 0.75)), L2 = normalize(vec3(-0.7, 0.4, 0.35));
  float d1 = max(dot(N, L1), 0.), d2 = max(dot(N, L2), 0.);
  vec3 H = normalize(L1 + V); float sp = pow(max(dot(N, H), 0.), 60.);
  vec3 R = reflect(-V, N);
  float env = smoothstep(.0, .9, R.z) * .55 + .25 * smoothstep(.35, .38, abs(fract(R.x * 1.3 + R.z * .4) - .5));
  float hemi = .5 + .5 * N.z;
  float fres = pow(1. - max(dot(N, V), 0.), 3.);
  float metal = uMode == 3 ? .15 : .55;
  vec3 col = base * (.30 + .70 * d1 + .30 * d2) * mix(vec3(.62,.66,.74), vec3(1.), hemi)
           + mix(vec3(.04), base, metal) * env * .55 + vec3(1.) * sp * (uMode == 3 ? .25 : .7) + vec3(.22,.55,.75) * fres * .35;
  if (back && a >= 0.99) { // inside the material (seen through a section): hatched
    float h = step(.5, fract((gl_FragCoord.x + gl_FragCoord.y) / 7.));
    col = mix(vec3(.55, .07, .16), vec3(.95, .3, .35), h) * (.6 + .4 * d1);
  }
  if (vFace == uSel) col = mix(col, vec3(.2, .9, 1.), .35 + .15 * sin(uTime * 5.));
  else if (vFace == uHov) col = mix(col, vec3(1.), .18);
  if (vFx.w > .75) col += vec3(1., .6, .15) * (.25 + .25 * sin(uTime * 7.)); // pulse: born/touched at the current step
  else if (vFx.w > .25) col += base * (.55 + .25 * sin(uTime * 3.)); // emissive: a broken binding glows
  o = vec4(col, a);
}`;
const LVS = `#version 300 es
in vec3 aPos; in float aFace; uniform mat4 uVP; uniform sampler2D uFT;
flat out vec4 vCol; out vec3 vPos;
void main(){ int f=int(aFace+.5); vCol=texelFetch(uFT,ivec2(f,0),0); vec3 p=aPos+texelFetch(uFT,ivec2(f,1),0).xyz; vPos=p; gl_Position=uVP*vec4(p,1.); gl_Position.z-=.0007*gl_Position.w; }`;
const LFS = `#version 300 es
precision highp float; flat in vec4 vCol; in vec3 vPos; uniform vec4 uClip; uniform vec3 uLine; uniform float uLA; out vec4 o;
void main(){ if (uClip.w>.5){ float c=uClip.x<.5?vPos.x:uClip.x<1.5?vPos.y:vPos.z; if(c>uClip.y) discard; }
  if (vCol.a < .01) discard; o = vec4(uLine, uLA * (vCol.a < .99 ? .55 : 1.)); }`;
const GVS = `#version 300 es
in vec2 aP; uniform mat4 uVP; uniform vec3 uC; uniform float uR; uniform float uZ; out vec2 vW;
void main(){ vec2 w = uC.xy + aP * uR; vW = w; gl_Position = uVP * vec4(w, uZ, 1.); }`;
const GFS = `#version 300 es
precision highp float; in vec2 vW; uniform vec3 uC; uniform float uR; uniform float uStep; out vec4 o;
void main(){ vec2 g = abs(fract(vW / uStep - .5) - .5) / fwidth(vW / uStep); float l = 1. - min(min(g.x, g.y), 1.);
  vec2 G = abs(fract(vW / (uStep * 5.) - .5) - .5) / fwidth(vW / (uStep * 5.)); float L = 1. - min(min(G.x, G.y), 1.);
  float r = length(vW - uC.xy) / uR; float fade = smoothstep(1., .15, r);
  float shadow = smoothstep(.55, 0., r) * .35;
  o = vec4(mix(vec3(.02,.03,.05), vec3(.22,.55,.75), l * .35 + L * .55), (l * .25 + L * .5) * fade + shadow * .0);
  o.rgb *= 1.; o.a = max(o.a, shadow); if (shadow > (l*.25+L*.5)*fade) o.rgb = vec3(0.); }`;

const P = { main: prog(VS, FS), line: prog(LVS, LFS), grid: prog(GVS, GFS) };
const ftex = gl.createTexture();
let G = null; // geometry for current specimen
const pickFB = gl.createFramebuffer(), pickTex = gl.createTexture(), pickDepth = gl.createRenderbuffer();

function buildGeometry() {
  const a = A(), F = a.faces.length, mesh = a.mesh;
  let ntri = 0; for (let i = 0; i < F; i++) ntri += mesh.tri[i].length / 3;
  const pos = new Float32Array(ntri * 9), nor = new Float32Array(ntri * 9), fid = new Float32Array(ntri * 3), vm = new Float32Array(ntri * 3), dsp = new Float32Array(ntri * 9);
  const lines = [], lfid = [];
  let k = 0;
  const lo = [1e9, 1e9, 1e9], hi = [-1e9, -1e9, -1e9];
  const cen = [];
  for (let i = 0; i < F; i++) {
    const p = mesh.pos[i], t = mesh.tri[i], s = mesh.vm ? mesh.vm[i] : null, u = mesh.u ? mesh.u[i] : null;
    let cx = 0, cy = 0, cz = 0, ca = 0;
    for (let j = 0; j < t.length; j += 3) {
      const ia = t[j], ib = t[j + 1], ic = t[j + 2];
      const A0 = [p[ia * 3], p[ia * 3 + 1], p[ia * 3 + 2]], B0 = [p[ib * 3], p[ib * 3 + 1], p[ib * 3 + 2]], C0 = [p[ic * 3], p[ic * 3 + 1], p[ic * 3 + 2]];
      const cr = cross(sub(B0, A0), sub(C0, A0)), n = norm(cr), ar = Math.hypot(...cr) / 2;
      cx += (A0[0] + B0[0] + C0[0]) / 3 * ar; cy += (A0[1] + B0[1] + C0[1]) / 3 * ar; cz += (A0[2] + B0[2] + C0[2]) / 3 * ar; ca += ar;
      [[A0, ia], [B0, ib], [C0, ic]].forEach(([q, vi]) => {
        pos.set(q, k * 3); nor.set(n, k * 3); fid[k] = i; vm[k] = s ? s[vi] : 0;
        if (u) dsp.set([u[vi * 3], u[vi * 3 + 1], u[vi * 3 + 2]], k * 3);
        for (let c = 0; c < 3; c++) { lo[c] = Math.min(lo[c], q[c]); hi[c] = Math.max(hi[c], q[c]); }
        k++;
      });
    }
    cen.push(ca ? [cx / ca, cy / ca, cz / ca] : [0, 0, 0]);
    // boundary edges of this face (welded by position): the B-rep edges, drawn crisp
    const key = j => `${Math.round(p[j * 3] * 500)},${Math.round(p[j * 3 + 1] * 500)},${Math.round(p[j * 3 + 2] * 500)}`;
    const wid = new Map(), vid = []; for (let j = 0; j < p.length / 3; j++) { const kk = key(j); if (!wid.has(kk)) wid.set(kk, j); vid.push(wid.get(kk)); }
    const cnt = new Map();
    for (let j = 0; j < t.length; j += 3) for (const [x, y] of [[t[j], t[j + 1]], [t[j + 1], t[j + 2]], [t[j + 2], t[j]]]) {
      const X = vid[x], Y = vid[y], e = X < Y ? X + "_" + Y : Y + "_" + X; cnt.set(e, (cnt.get(e) || 0) + 1);
    }
    for (const [e, c] of cnt) if (c === 1) { const [x, y] = e.split("_").map(Number); lines.push(p[x * 3], p[x * 3 + 1], p[x * 3 + 2], p[y * 3], p[y * 3 + 1], p[y * 3 + 2]); lfid.push(i, i); }
  }
  const mk = (arr, loc, size, prg) => { const b = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, b); gl.bufferData(gl.ARRAY_BUFFER, arr, gl.STATIC_DRAW); return { b, loc: gl.getAttribLocation(prg, loc), size }; };
  const vao = gl.createVertexArray(); gl.bindVertexArray(vao);
  [mk(pos, "aPos", 3, P.main), mk(nor, "aNor", 3, P.main), mk(fid, "aFace", 1, P.main), mk(vm, "aVm", 1, P.main), mk(dsp, "aDisp", 3, P.main)]
    .forEach(x => { if (x.loc < 0) return; gl.bindBuffer(gl.ARRAY_BUFFER, x.b); gl.enableVertexAttribArray(x.loc); gl.vertexAttribPointer(x.loc, x.size, gl.FLOAT, false, 0, 0); });
  const lvao = gl.createVertexArray(); gl.bindVertexArray(lvao);
  [mk(new Float32Array(lines), "aPos", 3, P.line), mk(new Float32Array(lfid), "aFace", 1, P.line)]
    .forEach(x => { gl.bindBuffer(gl.ARRAY_BUFFER, x.b); gl.enableVertexAttribArray(x.loc); gl.vertexAttribPointer(x.loc, x.size, gl.FLOAT, false, 0, 0); });
  const gvao = gl.createVertexArray(); gl.bindVertexArray(gvao);
  const gb = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, gb); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, 1, 1, -1, -1, 1, 1, -1, 1]), gl.STATIC_DRAW);
  const gl_ = gl.getAttribLocation(P.grid, "aP"); gl.enableVertexAttribArray(gl_); gl.vertexAttribPointer(gl_, 2, gl.FLOAT, false, 0, 0);
  gl.bindVertexArray(null);
  const diag = Math.hypot(hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]);
  G = { vao, lvao, gvao, n: k, nl: lines.length / 3, lo, hi, diag, cen, center: [(lo[0] + hi[0]) / 2, (lo[1] + hi[1]) / 2, (lo[2] + hi[2]) / 2] };
  cam.target = G.center.slice(); cam.dist = diag * (isWall() ? 1.35 : 1.5); cam.yaw = isWall() ? -1.25 : -0.95; cam.pitch = isWall() ? 0.22 : 0.52;
  const ue = a.cae ? a.cae.u_max : 0; G.defScale = ue ? diag * 0.045 / ue : 0;
}

/* per-face colour + visibility (row 0) and explode offset + pulse (row 1) */
function faceTexture() {
  const a = A(), F = a.faces.length, W = Math.max(256, F), data = new Float32Array(W * 2 * 4);
  const ops = opsOf(a), stepIdx = S.step;
  const refStatus = faceRefStatus();
  const real = {}; (a.realization || []).forEach(r => real[r.op] = r.realized);
  for (let i = 0; i < F; i++) {
    const f = a.faces[i];
    let c = [0.6, 0.64, 0.7], al = 1, glow = 0;
    if (isWall()) {
      c = f.part === "W-01" ? [0.72, 0.7, 0.66] : f.part.includes("glazing") ? [0.45, 0.75, 0.9] : [0.35, 0.3, 0.27];
      if (f.part.includes("glazing")) al = 0.45;
    } else if (S.mode === "feature") c = hex(PAL[(f.born ?? 0) % PAL.length]);
    else if (S.mode === "carrier") c = f.kind === "plane" ? [0.5, 0.58, 0.7] : [0.95, 0.72, 0.3];
    else if (S.mode === "thread") { const st = refStatus[i]; c = st ? hex(STC[st]) : hex(PAL[(f.born ?? 0) % PAL.length]).map(v => 0.28 + v * 0.3); if (st === "phantom" || st === "misbound" || st === "missing") glow = 0.5; }
    else if (S.mode === "probes") { c = [0.4, 0.45, 0.55]; al = 0.16; const op = ops[f.born]; if (op && real[op] === false && f.kind !== "plane") { c = hex("#e05cff"); al = 0.55; glow = 0.5; } }
    if (S.mode === "xray") al = 0.14;
    if (S.selOp && !isWall()) { const op = ops[f.born]; if (op !== S.selOp && !(f.touched || []).includes(ops.indexOf(S.selOp))) { c = c.map(x => x * 0.35); } }
    if (!isWall() && f.born != null && f.born > stepIdx) al = 0;
    data.set([...c, al], i * 4);
    let off = [0, 0, 0];
    if (S.explode && !isWall()) {
      const d = sub(G.cen[i], G.center), r = 0.18 * G.diag * (f.born || 0) / Math.max(1, ops.length - 1);
      off = scl(norm(d[2] > 0 ? [d[0] * 0.3, d[1] * 0.3, 1] : d), r);
    }
    const pulse = !isWall() && S.step < 1e8 && (f.born === S.step || (f.touched || []).includes(S.step)) ? 1 : 0;
    data.set([...off, pulse ? 1 : glow], (W + i) * 4);
  }
  gl.bindTexture(gl.TEXTURE_2D, ftex);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA32F, W, 2, 0, gl.RGBA, gl.FLOAT, data);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
}
const RANK = { missing: 5, misbound: 4, phantom: 3, rebound: 2, bound: 1 };
function faceRefStatus() {
  const a = A(), out = {};
  (a.refs || []).forEach(r => r.faces.forEach(i => { if (!out[i] || RANK[r.status] > RANK[out[i]]) out[i] = r.status; }));
  return out;
}

function resize() {
  const r = cv.getBoundingClientRect(), dpr = Math.min(2, devicePixelRatio || 1);
  for (const c of [cv, ov]) { c.width = Math.round(r.width * dpr); c.height = Math.round(r.height * dpr); }
  gl.bindTexture(gl.TEXTURE_2D, pickTex); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, cv.width, cv.height, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
  gl.bindRenderbuffer(gl.RENDERBUFFER, pickDepth); gl.renderbufferStorage(gl.RENDERBUFFER, gl.DEPTH_COMPONENT24, cv.width, cv.height);
  gl.bindFramebuffer(gl.FRAMEBUFFER, pickFB);
  gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, pickTex, 0);
  gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.RENDERBUFFER, pickDepth);
  gl.bindFramebuffer(gl.FRAMEBUFFER, null);
}

function camera() {
  const cp = Math.cos(cam.pitch), e = [cam.target[0] + cam.dist * cp * Math.cos(cam.yaw), cam.target[1] + cam.dist * cp * Math.sin(cam.yaw), cam.target[2] + cam.dist * Math.sin(cam.pitch)];
  EYE = e;
  VP = M4.mul(M4.persp(cam.fov, cv.width / cv.height, cam.dist * 0.02, cam.dist * 20), M4.look(e, cam.target, [0, 0, 1]));
}
function project(p) {
  const x = VP[0] * p[0] + VP[4] * p[1] + VP[8] * p[2] + VP[12], y = VP[1] * p[0] + VP[5] * p[1] + VP[9] * p[2] + VP[13], w = VP[3] * p[0] + VP[7] * p[1] + VP[11] * p[2] + VP[15];
  if (w <= 0) return null;
  return [(x / w * 0.5 + 0.5) * ov.width, (1 - (y / w * 0.5 + 0.5)) * ov.height, w];
}

function clipUniform() {
  if (S.clipAxis < 0 || !G) return [0, 0, 0, 0];
  const ax = S.clipAxis; return [ax, G.lo[ax] + (G.hi[ax] - G.lo[ax]) * S.clipV, 0, 1];
}
function vmMax() { const a = A(); return a.cae ? (a.cae.design_stress || a.cae.vm_p995) * 1.15 : 1; }

function draw(pick = false) {
  if (!G) return;
  camera();
  const t = (performance.now() - S.t0) / 1000;
  gl.bindFramebuffer(gl.FRAMEBUFFER, pick ? pickFB : null);
  gl.viewport(0, 0, cv.width, cv.height);
  gl.clearColor(pick ? 0 : 0.027, pick ? 0 : 0.04, pick ? 0 : 0.063, 1); gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
  gl.enable(gl.DEPTH_TEST);
  if (!pick) { // ground grid in model units
    gl.useProgram(P.grid); gl.bindVertexArray(G.gvao);
    gl.uniformMatrix4fv(gl.getUniformLocation(P.grid, "uVP"), false, VP);
    gl.uniform3fv(gl.getUniformLocation(P.grid, "uC"), G.center);
    gl.uniform1f(gl.getUniformLocation(P.grid, "uR"), G.diag * 1.6);
    gl.uniform1f(gl.getUniformLocation(P.grid, "uZ"), G.lo[2] - G.diag * 0.004);
    gl.uniform1f(gl.getUniformLocation(P.grid, "uStep"), isWall() ? 100 : 5);
    gl.enable(gl.BLEND); gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA); gl.depthMask(false);
    gl.drawArrays(gl.TRIANGLES, 0, 6); gl.depthMask(true); gl.disable(gl.BLEND);
  }
  gl.useProgram(P.main); gl.bindVertexArray(G.vao);
  const U = n => gl.getUniformLocation(P.main, n);
  gl.uniformMatrix4fv(U("uVP"), false, VP); gl.uniform3fv(U("uEye"), EYE);
  gl.uniform1i(U("uMode"), S.mode === "stress" ? 3 : 0); gl.uniform1f(U("uVmMax"), vmMax());
  gl.uniform4fv(U("uClip"), clipUniform()); gl.uniform1i(U("uSel"), S.sel); gl.uniform1i(U("uHov"), S.hover);
  gl.uniform1f(U("uTime"), t); gl.uniform1i(U("uPick"), pick ? 1 : 0);
  const def = S.mode === "stress" ? G.defScale * (0.5 + 0.5 * Math.sin(t * 1.6)) : 0;
  gl.uniform1f(U("uDef"), def);
  gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, ftex); gl.uniform1i(U("uFT"), 0);
  gl.enable(gl.POLYGON_OFFSET_FILL); gl.polygonOffset(1, 1);
  gl.uniform1i(U("uPass"), 0); gl.drawArrays(gl.TRIANGLES, 0, G.n);
  if (!pick) {
    gl.enable(gl.BLEND); gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA); gl.depthMask(false);
    gl.uniform1i(U("uPass"), 1); gl.drawArrays(gl.TRIANGLES, 0, G.n);
    gl.depthMask(true);
    gl.useProgram(P.line); gl.bindVertexArray(G.lvao);
    gl.uniformMatrix4fv(gl.getUniformLocation(P.line, "uVP"), false, VP);
    gl.uniform4fv(gl.getUniformLocation(P.line, "uClip"), clipUniform());
    gl.uniform1i(gl.getUniformLocation(P.line, "uFT"), 0);
    const xr = S.mode === "xray" || S.mode === "probes";
    gl.uniform3fv(gl.getUniformLocation(P.line, "uLine"), xr ? [0.25, 0.85, 1] : S.mode === "stress" ? [0.05, 0.05, 0.08] : [0.03, 0.05, 0.08]);
    gl.uniform1f(gl.getUniformLocation(P.line, "uLA"), xr ? 0.8 : 0.85);
    if (def === 0) gl.drawArrays(gl.LINES, 0, G.nl);
    gl.disable(gl.BLEND);
  }
  gl.disable(gl.POLYGON_OFFSET_FILL);
  gl.bindVertexArray(null);
  if (pick) gl.bindFramebuffer(gl.FRAMEBUFFER, null);
}

let pickXY = null, lastPick = 0;
function doPick() {
  if (!pickXY) return;
  draw(true);
  gl.bindFramebuffer(gl.FRAMEBUFFER, pickFB);
  const px = new Uint8Array(4), dpr = cv.width / cv.clientWidth;
  gl.readPixels(Math.round(pickXY[0] * dpr), Math.round(cv.height - pickXY[1] * dpr), 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px);
  gl.bindFramebuffer(gl.FRAMEBUFFER, null);
  const id = px[0] + px[1] * 256 - 1;
  if (id !== S.hover) { S.hover = id; tip(); }
}

/* ------------------------------------------------------------------ overlay (GD&T, probes, loads) */
function overlay() {
  const W = ov.width, H = ov.height, dpr = W / ov.clientWidth, a = A();
  g2.clearRect(0, 0, W, H);
  g2.save(); g2.scale(dpr, dpr);
  const pr = p => { const q = project(p); return q ? [q[0] / dpr, q[1] / dpr] : null; };
  // axis triad
  const o = [44, ov.clientHeight - 74], ax = [[1, 0, 0, "#ff4d6a", "X"], [0, 1, 0, "#3ee38a", "Y"], [0, 0, 1, "#4c8dff", "Z"]];
  for (const [x, y, z, c, l] of ax) {
    const v = [VP[0] * x + VP[4] * y + VP[8] * z, VP[1] * x + VP[5] * y + VP[9] * z]; const n = Math.hypot(...v) || 1;
    g2.strokeStyle = c; g2.lineWidth = 2; g2.beginPath(); g2.moveTo(...o); g2.lineTo(o[0] + v[0] / n * 26, o[1] - v[1] / n * 26); g2.stroke();
    g2.fillStyle = c; g2.font = "600 10px ui-monospace,monospace"; g2.fillText(l, o[0] + v[0] / n * 32 - 3, o[1] - v[1] / n * 32 + 3);
  }
  g2.fillStyle = "#56657a"; g2.font = "9.5px ui-monospace,monospace"; g2.fillText(isWall() ? "IFC Z-up · mm" : "source Z-up · mm (X3D: CADPart rotates to Y-up)", 14, ov.clientHeight - 30);
  if (isWall()) { wallOverlay(pr); g2.restore(); return; }
  const showGDT = S.lens !== "exec" && S.mode !== "stress" && S.mode !== "probes";
  // datums: GD&T datum feature symbol
  if (showGDT) for (const [k, d] of Object.entries(a.datums)) {
    if (!d.faces.length) continue;
    const f = a.faces[d.faces[0]], p = pr(f.cen); if (!p) continue;
    const q = [p[0] + 26, p[1] - 30];
    g2.strokeStyle = STC[d.status]; g2.fillStyle = "#06080cee"; g2.lineWidth = 1.2;
    g2.beginPath(); g2.moveTo(...p); g2.lineTo(q[0], q[1] + 8); g2.stroke();
    g2.beginPath(); g2.moveTo(p[0] - 5, p[1] + 3); g2.lineTo(p[0] + 5, p[1] + 3); g2.lineTo(p[0], p[1] - 5); g2.closePath(); g2.fillStyle = STC[d.status]; g2.fill();
    g2.fillStyle = "#06080cee"; g2.fillRect(q[0] - 9, q[1] - 9, 18, 17); g2.strokeRect(q[0] - 9, q[1] - 9, 18, 17);
    g2.fillStyle = "#e8f0fa"; g2.font = "700 12px ui-monospace,monospace"; g2.fillText(k, q[0] - 4, q[1] + 4);
  }
  // PMI feature-control frames at the hole they control
  if (showGDT && (S.lens === "shop" || S.lens === "eng")) {
    const byF = {}; a.pmi.forEach(p => (byF[p.feature] = byF[p.feature] || []).push(p));
    let n = 0;
    for (const [feat, ps] of Object.entries(byF)) {
      const H = (a.holes || []).find(h => h.op === feat);
      let anchor = null;
      if (H) anchor = add(H.origin, scl(H.axis, H.z1 != null ? H.z1 : 6));
      else if (ps[0].faces.length) anchor = a.faces[ps[0].faces[0]].cen;
      else { const op = a.ops.find(o => o.id === feat); if (op && op.params.cx != null) anchor = [op.params.cx, op.params.cy, op.params.h ? 11 : 6]; }
      if (!anchor) continue;
      const p = pr(anchor); if (!p) continue;
      const q = [p[0] - 150 + (n % 2) * 300 * 0, p[1] - 46 - (n % 3) * 26]; n++;
      g2.strokeStyle = "#8494aa"; g2.lineWidth = 1; g2.beginPath(); g2.moveTo(...p); g2.lineTo(q[0] + 120, q[1] + 8); g2.stroke();
      g2.fillStyle = "#8494aa"; g2.beginPath(); g2.arc(p[0], p[1], 2.2, 0, 7); g2.fill();
      let x = q[0];
      g2.font = "600 10.5px ui-monospace,monospace";
      for (const pm of ps) {
        const txt = pm.text, w = g2.measureText(txt).width + 10, col = STC[pm.status];
        g2.fillStyle = "#06080cf0"; g2.fillRect(x, q[1], w, 16); g2.strokeStyle = col; g2.strokeRect(x + 0.5, q[1] + 0.5, w, 16);
        g2.fillStyle = pm.status === "bound" || pm.status === "rebound" ? "#e8f0fa" : col; g2.fillText(txt, x + 5, q[1] + 12);
        x += w + 3;
      }
    }
  }
  // realization probes
  if (a.realization && (S.mode === "probes" || S.mode === "thread" || S.lens === "eng")) {
    for (const r of a.realization) {
      const p = pr(r.probe); if (!p) continue;
      const ok = r.realized, c = ok ? "#3ee38a" : "#e05cff", t = (performance.now() - S.t0) / 1000;
      g2.strokeStyle = c; g2.lineWidth = 1.5;
      const R = 7 + (ok ? 0 : 3 * Math.sin(t * 4));
      g2.beginPath(); g2.arc(p[0], p[1], R, 0, 7); g2.stroke();
      g2.beginPath(); g2.moveTo(p[0] - R - 4, p[1]); g2.lineTo(p[0] + R + 4, p[1]); g2.moveTo(p[0], p[1] - R - 4); g2.lineTo(p[0], p[1] + R + 4); g2.stroke();
      if (S.mode === "probes") {
        g2.font = "600 10px ui-monospace,monospace"; g2.fillStyle = c;
        g2.fillText(`${r.op}  w=${(+r.winding).toFixed(2)}  ${ok ? "✓" : r.want === 0 ? "SOLID: a plug" : "VOID: missing"}`, p[0] + R + 7, p[1] - 4);
      }
    }
  }
  // load case
  if (a.cae && (S.mode === "stress" || S.lens === "eng")) {
    const lc = a.cae.loadcase, sup = a.refs.find(r => r.kind === "cae" && r.ref.includes("support"));
    const lds = a.refs.filter(r => r.kind === "cae" && r.ref.includes("load"));
    if (sup && sup.faces.length) { const p = pr(a.faces[sup.faces[0]].cen); if (p) hatch(p, STC[sup.status]); }
    for (const L of lds) {
      if (!L.faces.length) continue;
      const f = a.faces[L.faces[0]], p = pr(f.cen); if (!p) continue;
      const used = L.status !== "misbound";
      arrow(p, used ? "#ff4d6a" : "#ff7a4588", used ? `${lc.force_N} N` : "intent target misbound", !used);
    }
    if (a.cae.refusal) { // ghost of what intent wanted
      const q = lc.load; const op = a.ops.find(o => o.id === q.op);
      if (op && op.params.cx != null) { const p = pr([op.params.cx, op.params.cy, q.expect]); if (p) { g2.setLineDash([4, 3]); g2.strokeStyle = "#ff7a45"; g2.beginPath(); g2.arc(p[0], p[1], 14, 0, 7); g2.stroke(); g2.setLineDash([]); g2.fillStyle = "#ff7a45"; g2.font = "600 10px ui-monospace,monospace"; g2.fillText(`intent: boss crown z=${q.expect} - no such face`, p[0] + 18, p[1] - 10); } }
    }
  }
  if (S.mode === "stress") legendStress();
  g2.restore();
}
function hatch(p, c) { g2.strokeStyle = c; g2.lineWidth = 1.5; g2.beginPath(); g2.moveTo(p[0] - 14, p[1] + 10); g2.lineTo(p[0] + 14, p[1] + 10); g2.stroke(); for (let i = -12; i <= 12; i += 6) { g2.beginPath(); g2.moveTo(p[0] + i, p[1] + 10); g2.lineTo(p[0] + i - 5, p[1] + 17); g2.stroke(); } g2.fillStyle = c; g2.font = "600 9.5px ui-monospace,monospace"; g2.fillText("FIXED", p[0] - 14, p[1] + 28); }
function arrow(p, c, label, dashed) { g2.strokeStyle = c; g2.fillStyle = c; g2.lineWidth = 2; if (dashed) g2.setLineDash([4, 3]); for (const dx of [-10, 0, 10]) { g2.beginPath(); g2.moveTo(p[0] + dx, p[1] - 46); g2.lineTo(p[0] + dx, p[1] - 6); g2.stroke(); g2.beginPath(); g2.moveTo(p[0] + dx, p[1] - 2); g2.lineTo(p[0] + dx - 4, p[1] - 10); g2.lineTo(p[0] + dx + 4, p[1] - 10); g2.fill(); } g2.setLineDash([]); g2.font = "600 10px ui-monospace,monospace"; g2.fillText(label, p[0] + 16, p[1] - 38); }
function legendStress() {
  const a = A(), x = 14, y = 70, h = 160, mx = vmMax();
  for (let i = 0; i < h; i++) { g2.fillStyle = css(turbo(1 - i / h)); g2.fillRect(x, y + i, 10, 1); }
  g2.fillStyle = "#d7e0ec"; g2.font = "10px ui-monospace,monospace";
  [0, 0.25, 0.5, 0.75, 1].forEach(f => g2.fillText(`${(mx * (1 - f)).toFixed(0)} MPa`, x + 15, y + f * h + 4));
  g2.fillStyle = "#8494aa"; g2.fillText("von Mises · deformation ×" + G.defScale.toFixed(0), x, y - 8);
  g2.fillStyle = "#ffb547"; g2.fillText(`yield ${a.material.yield_MPa} MPa`, x, y + h + 16);
}
function wallOverlay(pr) {
  const a = D.wall, labels = [["IfcWall W-01", [600, 0, 2200]], ["IfcOpeningElement O-01 (void)", [2000, 0, 2550]], ["IfcWindow WIN-01 (fills)", [2000, 0, 700]]];
  g2.font = "600 10.5px ui-monospace,monospace";
  for (const [t, p3] of labels) { const p = pr(p3); if (!p) continue; g2.fillStyle = "#06080ce0"; const w = g2.measureText(t).width + 10; g2.fillRect(p[0] - w / 2, p[1] - 9, w, 16); g2.strokeStyle = "#38d9f5"; g2.strokeRect(p[0] - w / 2, p[1] - 9, w, 16); g2.fillStyle = "#d7e0ec"; g2.fillText(t, p[0] - w / 2 + 5, p[1] + 3); }
  const c = [[1400, 0, 900], [2600, 0, 900], [2600, 0, 2400], [1400, 0, 2400]].map(pr);
  if (c.every(Boolean)) { g2.setLineDash([5, 4]); g2.strokeStyle = "#e05cff"; g2.lineWidth = 1.5; g2.beginPath(); c.forEach((p, i) => i ? g2.lineTo(...p) : g2.moveTo(...p)); g2.closePath(); g2.stroke(); g2.setLineDash([]); }
}

/* ------------------------------------------------------------------ interaction */
let drag = null;
cv.addEventListener("pointerdown", e => { drag = { x: e.clientX, y: e.clientY, b: e.button, sh: e.shiftKey, moved: false }; cv.setPointerCapture(e.pointerId); });
cv.addEventListener("pointermove", e => {
  const r = cv.getBoundingClientRect(); pickXY = [e.clientX - r.left, e.clientY - r.top];
  if (drag) {
    const dx = e.clientX - drag.x, dy = e.clientY - drag.y; if (Math.abs(dx) + Math.abs(dy) > 2) drag.moved = true;
    if (drag.b === 2 || drag.sh) { const s = cam.dist * 0.0016; const fwd = norm(sub(cam.target, EYE)), rt = norm(cross(fwd, [0, 0, 1])), up = cross(rt, fwd); cam.target = add(cam.target, add(scl(rt, -dx * s), scl(up, dy * s))); }
    else { cam.yaw -= dx * 0.007; cam.pitch = Math.max(-1.5, Math.min(1.5, cam.pitch + dy * 0.007)); }
    drag.x = e.clientX; drag.y = e.clientY;
  }
  const tp = $("#tip"); tp.style.left = (pickXY[0] + 16) + "px"; tp.style.top = (pickXY[1] + 12) + "px";
});
cv.addEventListener("pointerup", e => { if (drag && !drag.moved) { const r = cv.getBoundingClientRect(); pickXY = [e.clientX - r.left, e.clientY - r.top]; doPick(); selectFace(S.hover, true); } drag = null; });
cv.addEventListener("pointerleave", () => { pickXY = null; S.hover = -1; tip(); });
cv.addEventListener("contextmenu", e => e.preventDefault());
cv.addEventListener("wheel", e => { e.preventDefault(); cam.dist *= Math.exp(e.deltaY * 0.0012); }, { passive: false });
cv.addEventListener("dblclick", () => { if (S.hover >= 0) cam.target = G.cen[S.hover].slice(); });

function tip() {
  const t = $("#tip"), a = A();
  if (S.hover < 0 || !a.faces[S.hover]) { t.style.display = "none"; return; }
  const f = a.faces[S.hover], ops = opsOf(a);
  const refs = (a.refs || []).filter(r => r.faces.includes(S.hover));
  t.style.display = "block";
  t.innerHTML = isWall() ? `<b>${esc(f.name)}</b><br>part ${esc(f.part)} · ${esc(f.kind)}<br>area ${fmt(f.area / 1e6, 3)} m²`
    : `<b>CADFace F${String(S.hover).padStart(3, "0")}</b> <span class="faint">${esc(f.name)}</span><br>
    carrier <span class="cy">${esc(f.kind)}</span> · loops ${f.loops} · area ${fmt(f.area, 3)} mm²${f.flipped ? ' · <span class="am">orientation repaired</span>' : ""}<br>
    born of <b>${esc(ops[f.born] || "?")}</b>${f.touched.length ? " · changed by " + f.touched.map(i => esc(ops[i])).join(", ") : ""}<br>
    σvM max <b>${fmt(f.vm_max, 1)}</b> MPa · mean ${fmt(f.vm_mean, 1)}<br>
    ${refs.length ? refs.map(r => `<span class="s-${r.status}">● ${esc(r.status)}</span> ${esc(r.ref)}`).join("<br>") : '<span class="faint">no downstream reference binds here</span>'}`;
}

function selectFace(i, fromView) {
  S.sel = i; faceTexture();
  if (i >= 0 && fromView) findInSource(i);
  hud();
}

/* ------------------------------------------------------------------ source drawer */
let SRC = { kind: "x3d", lines: [] };
function hl(line) {
  let s = esc(line);
  if (/^\s*&lt;!--/.test(s)) return `<span class="t-com">${s}</span>`;
  s = s.replace(/(&lt;\/?)([A-Za-z:]+)/g, (m, a, b) => `${a}<span class="${/^CAD/.test(b) ? "t-cad" : /^Metadata/.test(b) ? "t-meta" : "t-tag"}">${b}</span>`);
  s = s.replace(/ ([A-Za-z:_]+)=(&#39;|&quot;)(.*?)\2/g, (m, k, q, v) => ` <span class="t-att">${k}</span>=${q}<span class="t-val">${v.length > 240 ? v.slice(0, 240) + "…" : v}</span>${q}`);
  return s;
}
function showSource(kind) {
  SRC.kind = kind;
  document.querySelectorAll(".dtabs button[data-d]").forEach(b => b.classList.toggle("on", b.dataset.d === kind));
  const a = A();
  let text = "";
  if (kind === "x3d") text = a.hub_display || "";
  else if (kind === "ifc") text = D.wall.ifc_text;
  else if (kind === "tape") text = isWall() ? D.wall.tape.map(t => `${t.step.padEnd(8)} IFC  ${t.ifc}\n         X3D  ${t.x3d}`).join("\n") : (a.hub_display.match(/<MetadataSet DEF="mlab_ops"[\s\S]*?<\/MetadataSet>\s*\n/)||[""])[0].replace(/></g, ">\n<");
  else if (kind === "scad") text = a.scad || "(the OpenSCAD re-expression is written to runs/<specimen>/part.scad; emitted, not evaluated)";
  SRC.lines = text.split("\n");
  const pre = $("#src");
  pre.innerHTML = SRC.lines.map((l, i) => `<span class="ln" data-n="${i + 1}">${kind === "x3d" || kind === "tape" ? hl(l) : esc(l)}</span>`).join("");
}
$("#src").addEventListener("click", e => {
  const ln = e.target.closest(".ln"); if (!ln) return;
  const m = SRC.lines[+ln.dataset.n - 1].match(/DEF='W?F(\d+)'/);
  if (m) { selectFace(+m[1], false); document.querySelectorAll("#src .hit").forEach(x => x.classList.remove("hit")); ln.classList.add("hit"); }
});
function findInSource(i) {
  if (SRC.kind !== "x3d") showSource("x3d");
  const tag = isWall() ? `DEF='WF${String(i).padStart(2, "0")}'` : `DEF='F${String(i).padStart(3, "0")}'`;
  const n = SRC.lines.findIndex(l => l.includes(tag)); if (n < 0) return;
  document.querySelectorAll("#src .hit").forEach(x => x.classList.remove("hit"));
  const el = $(`#src .ln[data-n="${n + 1}"]`); if (!el) return;
  for (let k = n; k < Math.min(SRC.lines.length, n + 16); k++) { const e2 = $(`#src .ln[data-n="${k + 1}"]`); e2 && e2.classList.add("hit"); if (SRC.lines[k].includes("</CADFace>")) break; }
  el.scrollIntoView({ block: "center" });
}
document.querySelectorAll(".dtabs button[data-d]").forEach(b => b.onclick = () => showSource(b.dataset.d));
$("#dtoggle").onclick = () => { const cur = getComputedStyle(document.documentElement).getPropertyValue("--drawer").trim(); document.documentElement.style.setProperty("--drawer", cur === "34px" ? "210px" : "34px"); setTimeout(resize, 30); };

/* ------------------------------------------------------------------ charts (canvas, hand drawn) */
function chart(el, h, fn) {
  const c = document.createElement("canvas"); c.className = "chart"; c.style.height = h + "px"; el.appendChild(c);
  requestAnimationFrame(() => { const dpr = Math.min(2, devicePixelRatio || 1); c.width = c.clientWidth * dpr; c.height = h * dpr; const x = c.getContext("2d"); x.scale(dpr, dpr); fn(x, c.clientWidth, h); });
  return c;
}
function gauge(x, w, h, v, label, sub) {
  const cx = w / 2, cy = h - 18, r = Math.min(w / 2 - 10, h - 30);
  x.lineWidth = 12; x.lineCap = "butt";
  for (let i = 0; i < 60; i++) { const a0 = Math.PI + i / 60 * Math.PI, a1 = a0 + Math.PI / 60 * 0.8; x.strokeStyle = i / 60 < v / 100 ? css(turbo(0.15 + 0.7 * i / 60)) : "#141c29"; x.beginPath(); x.arc(cx, cy, r, a0, a1); x.stroke(); }
  x.fillStyle = "#d7e0ec"; x.font = "600 30px ui-monospace,monospace"; x.textAlign = "center"; x.fillText(v.toFixed(0), cx, cy - 8);
  x.fillStyle = "#8494aa"; x.font = "10px ui-monospace,monospace"; x.fillText(label, cx, cy + 10); x.textAlign = "left";
}
function bars(x, w, h, rows, opt = {}) {
  const lw = opt.lw || 110, bh = Math.min(16, (h - 6) / rows.length - 3), mx = opt.max || Math.max(...rows.map(r => Math.abs(r.v)), 1e-9);
  rows.forEach((r, i) => {
    const y = 3 + i * (bh + 3);
    x.fillStyle = "#8494aa"; x.font = "10px ui-monospace,monospace"; x.fillText(r.k.slice(0, 18), 0, y + bh - 3);
    const L = opt.log ? Math.max(0, Math.log10(Math.abs(r.v) + 1e-3) + 3) / (Math.log10(mx + 1e-3) + 3) : Math.abs(r.v) / mx;
    x.fillStyle = "#141c29"; x.fillRect(lw, y, w - lw - 60, bh);
    x.fillStyle = r.c || "#38d9f5"; x.fillRect(lw, y, (w - lw - 60) * Math.min(1, L), bh);
    if (r.glow) { x.shadowColor = r.c; x.shadowBlur = 12; x.fillRect(lw, y, (w - lw - 60) * Math.min(1, L), bh); x.shadowBlur = 0; }
    x.fillStyle = "#d7e0ec"; x.fillText(r.t ?? fmt(r.v), w - 56, y + bh - 3);
  });
}

/* the thread loom: ops -> faces -> consumers, coloured by binding status */
function loom(x, w, h, a) {
  const ops = a.ops.map(o => o.id), refs = a.refs;
  const col = [16, w * 0.5, w - 16];
  const yOp = i => 14 + i * (h - 28) / Math.max(1, ops.length - 1);
  const yRef = i => 10 + i * (h - 20) / Math.max(1, refs.length - 1);
  const faceY = new Map(); const F = a.faces.length;
  a.faces.forEach((f, i) => faceY.set(i, 8 + (f.born * 1000 + i) / (ops.length * 1000) * (h - 16)));
  // op -> face threads
  x.globalAlpha = 0.18; x.lineWidth = 0.6;
  a.faces.forEach((f, i) => { x.strokeStyle = PAL[f.born % PAL.length]; x.beginPath(); x.moveTo(col[0], yOp(f.born)); x.bezierCurveTo(col[1] * 0.5, yOp(f.born), col[1] * 0.6, faceY.get(i), col[1], faceY.get(i)); x.stroke(); });
  // face -> consumer threads
  x.globalAlpha = 0.55; x.lineWidth = 0.8;
  refs.forEach((r, j) => {
    x.strokeStyle = STC[r.status];
    const fs = r.faces.length ? r.faces : [];
    if (!fs.length) { x.setLineDash([3, 3]); x.beginPath(); x.moveTo(col[1] + 20, yRef(j)); x.lineTo(col[2], yRef(j)); x.stroke(); x.setLineDash([]); }
    fs.slice(0, 40).forEach(i => { x.beginPath(); x.moveTo(col[1], faceY.get(i)); x.bezierCurveTo(col[1] + 60, faceY.get(i), col[2] - 70, yRef(j), col[2] - 4, yRef(j)); x.stroke(); });
  });
  x.globalAlpha = 1;
  ops.forEach((o, i) => { x.fillStyle = PAL[i % PAL.length]; x.fillRect(col[0] - 6, yOp(i) - 5, 6, 10); x.fillStyle = "#b8c4d4"; x.font = "9.5px ui-monospace,monospace"; x.fillText(o, col[0] + 4, yOp(i) + 3); });
  x.fillStyle = "#38d9f533"; x.fillRect(col[1] - 1, 4, 3, h - 8);
  refs.forEach((r, j) => { x.fillStyle = STC[r.status]; x.beginPath(); x.arc(col[2], yRef(j), 3, 0, 7); x.fill(); });
  x.fillStyle = "#56657a"; x.font = "9px ui-monospace,monospace"; x.fillText("INTENT (tape)", col[0], h - 1); x.fillText(`${F} CADFaces`, col[1] - 24, h - 1); x.textAlign = "right"; x.fillText("CONSUMERS", col[2], h - 1); x.textAlign = "left";
}

/* force layout for graphs (B-rep adjacency, IFC entities) */
function forceGraph(x, w, h, nodes, edges, colorOf, opt = {}) {
  const n = nodes.length, P = nodes.map((_, i) => [w / 2 + Math.cos(i * 2.4) * w * 0.3 * Math.sqrt(i / n), h / 2 + Math.sin(i * 2.4) * h * 0.3 * Math.sqrt(i / n)]);
  const V = P.map(() => [0, 0]);
  for (let it = 0; it < 260; it++) {
    for (let i = 0; i < n; i++) for (let j = i + 1; j < n; j++) { const dx = P[i][0] - P[j][0], dy = P[i][1] - P[j][1], d2 = dx * dx + dy * dy + 0.01, f = (opt.rep || 260) / d2; V[i][0] += dx * f; V[i][1] += dy * f; V[j][0] -= dx * f; V[j][1] -= dy * f; }
    for (const [a, b] of edges) { const dx = P[b][0] - P[a][0], dy = P[b][1] - P[a][1], d = Math.hypot(dx, dy) + 0.01, f = (d - (opt.len || 16)) * 0.02; V[a][0] += dx / d * f * d * 0.05; V[a][1] += dy / d * f * d * 0.05; V[b][0] -= dx / d * f * d * 0.05; V[b][1] -= dy / d * f * d * 0.05; }
    for (let i = 0; i < n; i++) { V[i][0] += (w / 2 - P[i][0]) * 0.004; V[i][1] += (h / 2 - P[i][1]) * 0.004; P[i][0] += Math.max(-6, Math.min(6, V[i][0])); P[i][1] += Math.max(-6, Math.min(6, V[i][1])); V[i][0] *= 0.55; V[i][1] *= 0.55; P[i][0] = Math.max(6, Math.min(w - 6, P[i][0])); P[i][1] = Math.max(6, Math.min(h - 6, P[i][1])); }
  }
  x.lineWidth = 0.6; x.strokeStyle = "#38d9f530";
  for (const [a, b] of edges) { x.beginPath(); x.moveTo(...P[a]); x.lineTo(...P[b]); x.stroke(); }
  nodes.forEach((nd, i) => { x.fillStyle = colorOf(nd, i); x.shadowColor = x.fillStyle; x.shadowBlur = 6; x.beginPath(); x.arc(P[i][0], P[i][1], opt.r ? opt.r(nd) : 3, 0, 7); x.fill(); });
  x.shadowBlur = 0;
  if (opt.label) nodes.forEach((nd, i) => { const t = opt.label(nd); if (t) { x.fillStyle = "#b8c4d4"; x.font = "9px ui-monospace,monospace"; x.fillText(t, P[i][0] + 5, P[i][1] - 4); } });
  return P;
}

/* ------------------------------------------------------------------ panels */
const tile = (k, v, u = "", c = "") => `<div class="tile"><div class="k">${esc(k)}</div><div class="v ${c}">${v}</div><div class="u">${esc(u)}</div></div>`;
const gb = g => `<span class="g g${esc(g)}">${esc(g)}</span>`;
const stt = s => `<span class="st s-${esc(s)}">${esc(String(s).toUpperCase())}</span>`;
function panel(root, title, sub, html) { const d = document.createElement("div"); d.className = "p"; d.innerHTML = `<h3>${esc(title)}<small>${esc(sub || "")}</small></h3>${html || ""}`; root.appendChild(d); return d; }

function left() {
  const L = $("#left"); L.innerHTML = "";
  if (isWall()) return leftWall(L);
  const a = A(), ops = opsOf(a), real = {}; a.realization.forEach(r => real[r.op] = r);
  const fr = {}; a.fragility.forEach(f => fr[f.op] = f); const bl = {}; a.blast.forEach(b => bl[b.op] = b);
  const story = a.best_hypothesis === "as-reported"
    ? `<div class="ok"><b class="gr">Intent, shape and evidence agree.</b> Every feature probed as really there; the volume matches the tape to ${fmt(a.mass.volume - a.v_reported, 3)} mm³.</div>`
    : `<div class="alarm"><b>The kernel said “pass” ${a.fragility.filter(f => f.status === "pass").length - 1} times. ${a.realization.filter(r => !r.realized && r.reported === "pass").length} of those features are not there.</b><br>
       The base solid came out inside-out, so every cut ran as a union and every union as a cut (De Morgan). The three “holes” are solid aluminium plugs; the boss is a 0.5 mm pocket.
       Story test: <span class="mono">${esc(a.best_hypothesis)}</span> explains the measured volume to <b class="mono">${fmt(a.hypotheses.find(h => h.id === a.best_hypothesis).residual, 3)} mm³</b>.</div>`;
  panel(L, A().title, a.role, `<p class="lede">${story}</p>`);
  const p = panel(L, "Intent tape", "kernel claim vs probe", "");
  ops.forEach((o, i) => {
    const r = real[o], f = fr[o], b = bl[o], op = a.ops[i];
    const v = !r ? "" : r.realized ? `<span class="verdict v-ok">REAL</span>` : r.reported === "pass" ? `<span class="verdict v-ghost">PHANTOM</span>` : `<span class="verdict v-bad">REFUSED</span>`;
    const el = document.createElement("div"); el.className = "op" + (S.selOp === o ? " on" : "");
    const par = Object.entries(op.params).map(([k, v]) => `${k}=${Array.isArray(v) ? v.join(" ") : v}`).join(" ");
    el.innerHTML = `<i class="sw" style="background:${PAL[i % PAL.length]}"></i><div><div class="nm">${esc(o)} <span class="kd">${esc(op.kind)}</span></div><div class="kd">${esc(par)}</div></div>${v}
      <div class="meta"><span>kernel <b class="s-${esc(f ? f.status : "")}">${esc(f ? f.status : "")}</b></span><span>born ${b.faces_born}</span><span>touched ${b.faces_touched}</span>
      <span>w=${r ? fmt(r.winding, 2) : "—"}</span><span>blast ${b.refs.length}</span><span title="search effort in the (overshoot, tol) ladder">fragility</span><span class="bar" style="width:46px;display:inline-block;margin-top:3px"><i style="width:${(f ? f.fragility : 0) * 100}%;background:${css(turbo(0.2 + 0.75 * (f ? f.fragility : 0)))}"></i></span>
      ${f && f.ms > 1000 ? `<span>${(f.ms / 1000).toFixed(1)} s</span>` : ""}</div>`;
    el.onclick = () => { S.selOp = S.selOp === o ? null : o; faceTexture(); left(); };
    p.appendChild(el);
  });
  const g = panel(L, "Face genealogy", "carrier hash = persistent name", "");
  chart(g, 120, (x, w, h) => {
    const T = a.timeline, mx = Math.max(...T.map(t => t.faces));
    T.forEach((t, i) => {
      const bw = (w - 20) / T.length, X = 10 + i * bw, k = t.faces / mx * (h - 30);
      x.fillStyle = "#141c29"; x.fillRect(X + 2, h - 16 - k, bw - 4, k);
      x.fillStyle = PAL[i % PAL.length]; x.fillRect(X + 2, h - 16 - t.born / mx * (h - 30), bw - 4, t.born / mx * (h - 30));
      x.fillStyle = "#ffb547"; x.fillRect(X + 2, h - 16 - k, bw - 4, Math.min(k, 2 + t.changed * 2));
      x.fillStyle = "#8494aa"; x.font = "9px ui-monospace,monospace"; x.fillText(String(t.faces), X + 4, h - 19 - k); x.fillText(t.op.split("_")[0], X + 3, h - 4);
    });
  });
  panel(L, "", "", `<div class="legend"><span><i style="background:#38d9f5"></i>faces born at the op</span><span><i style="background:#ffb547"></i>carriers changed</span><span><i style="background:#141c29"></i>faces alive</span></div>
    <p>Faces are named by the kernel's content hash of their carrier surface: a cut never changes the plane a face lies on, so the name survives. ${a.faces.length} CADFaces, ${a.edges} B-rep edges.</p>`);
}
function leftWall(L) {
  const a = D.wall;
  panel(L, a.title, a.role, `<p class="lede">IFC does not store the hole in the wall. It stores an <b>IfcOpeningElement</b> and a relationship that says “subtract this” (<b>IfcRelVoidsElement</b>), and a window related to the opening by <b>IfcRelFillsElement</b>. That is a feature tape. The hub evaluates it exactly and binds the result to <b>CADPart</b>s carrying the GUIDs.</p>`);
  const p = panel(L, "IFC tape → X3D", "", "");
  a.tape.forEach((t, i) => { const el = document.createElement("div"); el.className = "op"; el.innerHTML = `<i class="sw" style="background:${PAL[i + 1]}"></i><div><div class="nm">${esc(t.step)}</div><div class="kd">${esc(t.ifc)}</div><div class="kd cy">${esc(t.x3d)}</div></div>`; p.appendChild(el); });
  panel(L, "GUIDs", "IfcGloballyUniqueId, deterministic", `<table>${Object.entries(a.guids).map(([k, v]) => `<tr><td class="faint">${esc(k)}</td><td class="mono">${esc(v)}</td></tr>`).join("")}</table>`);
}

function right() {
  const R = $("#right"); R.innerHTML = "";
  if (isWall()) return rightWall(R);
  ({ shop: rightShop, eng: rightEng, exec: rightExec }[S.lens] || rightEng)(R, A());
}

function rightShop(R, a) {
  const pl = a.plan;
  panel(R, "Traveler", `${pl.n_setups} setups · ${fmt(pl.cycle_min, 1)} min cycle`, Object.entries(pl.setups).map(([k, items], i) => `
    <div class="tile" style="margin-bottom:5px"><div class="k">OP${(i + 2) * 10} · setup ${esc(k)} ${k === "+X" ? '<span class="am">· 2nd fixture or 4th axis</span>' : ""}</div>
    ${items.map(t => { const op = (t.match(/(s\d_\w+|b\d_\w+)/) || [])[1]; const r = op && a.realization.find(x => x.op === op); const st = r ? (r.realized ? "ok" : r.reported === "pass" ? "ghost" : "bad") : "";
      return `<div class="mono" style="font-size:10.5px;display:flex;justify-content:space-between"><span>▸ ${esc(t)}</span>${st === "ghost" ? '<span class="verdict v-ghost">MODEL HAS NO HOLE</span>' : st === "bad" ? '<span class="verdict v-bad">NOT IN MODEL</span>' : ""}</div>`; }).join("")}</div>`).join("")
    + `<div class="tile"><div class="k">OP${(Object.keys(pl.setups).length + 2) * 10} · deburr · OP${(Object.keys(pl.setups).length + 3) * 10} · inspect</div><div class="mono" style="font-size:10.5px">▸ break edges 0.2 max · ▸ first article on CMM (${fmt(D.shop.cmm_first_article_min, 0)} min)</div></div>`);
  panel(R, "Drill chart", "datum origin A|B|C", `<table><tr><th>HOLE</th><th>Ø</th><th>DRILL</th><th>X</th><th>Y</th><th>Z</th><th>DEPTH</th><th>L/D</th><th></th></tr>${a.chart.map(r => r.built ? `<tr><td>${esc(r.op)}</td><td class="n">${fmt(r.d, 1)}</td><td class="n">${fmt(r.drill, 1)}${r.drill_exact ? "" : "*"}</td><td class="n">${fmt(r.origin[0], 1)}</td><td class="n">${fmt(r.origin[1], 1)}</td><td class="n">${fmt(r.origin[2], 1)}</td><td class="n">${fmt(r.depth, 2)}</td><td class="n">${fmt(r.ld, 1)}</td><td>${r.realized ? '<span class="gr">✓</span>' : '<span class="verdict v-ghost">PLUG</span>'}</td></tr>` : `<tr><td>${esc(r.op)}</td><td class="n">${fmt(r.d, 1)}</td><td colspan="7" class="rd">not in the model (kernel refused)</td></tr>`).join("")}</table>
    <p class="faint">Fit: ${a.chart.filter(r => r.built).map(r => `${esc(r.op)} Ø${fmt(r.d, 1)} ≈ ISO 273 ${esc(r.iso273)} (${r.iso273_dev >= 0 ? "+" : ""}${fmt(r.iso273_dev, 1)}); ${esc(r.tap)}`).join(" · ")}</p>`);
  panel(R, "Inspection plan", "gauges + CMM", `<table><tr><th>ID</th><th>CALLOUT</th><th>METHOD</th><th>PTS</th><th></th></tr>${a.inspect.map(r => `<tr><td>${esc(r.id)}</td><td>${esc(r.text)}</td><td class="dim">${esc(r.gauge)}</td><td class="n">${r.points}</td><td>${stt(r.status)}</td></tr>`).join("")}</table>`);
  const ff = a.fastener.map(f => `<tr><td>${esc(f.hole)}</td><td class="n">${fmt(f.H_mmc, 2)}</td><td class="n">${fmt(f.F, 2)}</td><td class="n">Ø${fmt(f.allowed, 2)}</td><td class="n">Ø${fmt(f.specified, 2)}</td><td class="n gr">+${fmt(f.allowed - f.specified, 2)}</td></tr>`).join("");
  panel(R, "Will the screws go in?", "floating-fastener formula T = H − F", `<table><tr><th>HOLE</th><th>H MMC</th><th>F</th><th>ALLOWED</th><th>SPEC</th><th>SPARE</th></tr>${ff}</table>
    ${a.stack ? `<p>Hole-to-hole ${fmt(a.stack.nominal, 2)} mm: worst case ±${fmt(a.stack.worst, 3)}, RSS ±${fmt(a.stack.rss, 3)}.</p>` : ""}`);
  panel(R, "DFM", "measured on the voxelised as-built", a.dfm.map(c => `<div style="display:flex;gap:6px;font-size:10.5px;padding:2px 0"><span class="st s-${esc(c.status)}">${esc(c.status.toUpperCase())}</span><span class="dim">${esc(c.msg)}</span></div>`).join(""));
  panel(R, "Stock & chips", "", `<div class="grid3">${tile("stock", pl.stock_mm.map(v => fmt(v, 0)).join("×"), "mm")}${tile("buy-to-fly", fmt(pl.buy_to_fly, 2), "stock / part")}${tile("chips", fmt(pl.chips_kg * 1000, 0), "g of 6061")}</div>`);
}

function rightEng(R, a) {
  const L = panel(R, "The thread loom", `${a.thread.bound} bound · ${a.thread.rebound} rebound · ${a.thread.phantom} phantom · ${a.thread.misbound} misbound · ${a.thread.missing} missing`, "");
  chart(L, 250, (x, w, h) => loom(x, w, h, a));
  L.insertAdjacentHTML("beforeend", `<div class="legend">${["bound", "rebound", "phantom", "misbound", "missing"].map(s => `<span><i style="background:${STC[s]}"></i>${s}</span>`).join("")}</div>`);
  const hy = panel(R, "Story test", "which account of the kernel explains the measured volume?", "");
  chart(hy, 20 + a.hypotheses.length * 19, (x, w, h) => bars(x, w, h, a.hypotheses.map(hh => ({ k: hh.id, v: Math.abs(hh.residual), t: (hh.residual >= 0 ? "+" : "") + fmt(hh.residual, 3), c: hh.id === a.best_hypothesis ? "#3ee38a" : "#ff4d6a88", glow: hh.id === a.best_hypothesis })), { lw: 140, log: true }));
  hy.insertAdjacentHTML("beforeend", `<p>|residual| mm³, log scale. Measured ${fmt(a.mass.volume, 3)} mm³ (divergence theorem over per-face oriented triangles, after parity repair of ${a.faces.filter(f => f.flipped).length} face flags).</p>`);
  panel(R, "Realization probes", "generalized winding number", `<table><tr><th>OP</th><th>WANT</th><th>w</th><th>KERNEL</th><th>PROBE</th></tr>${a.realization.map(r => `<tr><td>${esc(r.op)}</td><td>${r.want ? "material" : "void"}</td><td class="n ${r.realized ? "gr" : "mg"}">${fmt(r.winding, 3)}</td><td>${stt(r.reported)}</td><td class="faint">${r.probe.map(v => fmt(v, 1)).join(", ")}</td></tr>`).join("")}</table>`);
  const c = a.cae, cal = c.calibration;
  panel(R, "CAE · " + c.loadcase.id, c.loadcase.name, `${c.refusal ? `<div class="alarm"><b>${esc(c.refusal.code)}</b> ${esc(c.refusal.msg)} Solved on the declared fallback: <b>${esc(c.used_load)}</b>.</div>` : ""}
    <div class="grid3">${tile("SF", fmt(c.sf, 2), "vs 2.0", c.sf >= 2 ? "gr" : "rd")}${tile("design σ", fmt(c.design_stress, 1), "MPa = max(FE p99.5, hand)")}${tile("δ max", fmt(c.u_max, 3), "mm")}
    ${tile("FE p99.5", fmt(c.vm_p995, 1), "MPa")}${tile("hand σ", c.hand ? fmt(c.hand.sigma, 1) : "—", c.hand ? "M·c/I, MPa" : "")}${tile("peak", fmt(c.vm_max, 0), "MPa (singular corner)")}</div>
    <p>${c.n_el.toLocaleString()} hex8 · ${c.n_dof.toLocaleString()} DOF · ${esc(c.method)} in ${(c.ms_solve / 1000).toFixed(1)} s · reaction ${fmt(c.reaction, 2)} N. Calibrated on a ${cal.L}×${cal.b}×${cal.t} cantilever: FE/Timoshenko = <b>${fmt(cal.ratio, 4)}</b>.</p>`);
  const an = panel(R, "Stress ancestry", "which op bore the hottest 1 % of surface", "");
  chart(an, 14 + c.ancestry.length * 19, (x, w, h) => bars(x, w, h, c.ancestry.map((r, i) => ({ k: r.op, v: r.share, t: (r.share * 100).toFixed(0) + " %", c: PAL[a.ops.findIndex(o => o.id === r.op) % PAL.length] })), { lw: 100, max: 1 }));
  const m = a.mass;
  panel(R, "Mass properties", "6061-T6 · about the COM", `<div class="grid3">${tile("volume", fmt(m.volume, 1), "mm³")}${tile("mass", fmt(m.mass_g, 2), "g")}${tile("area", fmt(m.area, 0), "mm²")}</div>
    <p class="mono" style="font-size:10px">COM ${m.com.map(v => fmt(v, 3)).join(", ")} mm<br>I₁₂₃ ${m.principal.map(v => fmt(v, 0)).join(" · ")} g·mm²</p>`);
  const ev = a.claims;
  panel(R, "Evidence ledger", `${ev.filter(c => c.grade === "C").length} C · ${ev.filter(c => c.grade === "L").length} L · ${ev.filter(c => c.grade === "S").length} S`, `<table>${ev.map(c => `<tr><td>${gb(c.grade)}</td><td>${stt(c.status)}</td><td title="${esc(c.detail)}">${esc(c.witness)}<div class="faint" style="font-size:9.5px">${esc((c.detail || "").slice(0, 150))}</div></td><td class="n">${c.value == null ? "" : esc(typeof c.value === "number" ? fmt(c.value, 3) : c.value)}</td></tr>`).join("")}</table>`);
  const gr = panel(R, "B-rep adjacency", `${a.faces.length} faces · ${a.adjacency.length} shared-edge links`, "");
  chart(gr, 230, (x, w, h) => forceGraph(x, w, h, a.faces, a.adjacency.map(e => [e[0], e[1]]), f => PAL[f.born % PAL.length], { r: f => f.kind === "plane" ? 4 : 2.2, rep: 90, len: 10 }));
  panel(R, "X3D lint", `${a.hub_bytes ? (a.hub_bytes / 1e6).toFixed(2) + " MB hub.x3d" : ""}`, (a.lint || []).map(l => `<div style="font-size:10.5px">${gb(l.grade)} ${stt(l.status)} <b>${esc(l.rule)}</b> <span class="dim">${esc(l.detail)}</span></div>`).join("") + `<p class="faint">The source tape needed ${a.tape_normalized} containerField fixes to be strict X3D.</p>`);
  if (a.loss) panel(R, "Loss receipt, corrected", "bridge said → hub does", `<table>${a.loss.rows.map(r => { const fix = /unit/.test(r.property) ? "kept · C (UNIT statements)" : /face identity/.test(r.property) ? "kept · C (CADFace + carrier names)" : /analytic/.test(r.property) ? "kept by digest · C (STEP sha256)" : ""; return `<tr><td>${esc(r.property)}</td><td>${stt(r.disposition === "kept" ? "pass" : "fail")}</td><td class="gr">${esc(fix)}</td></tr>`; }).join("")}</table>`);
}

function rightExec(R, a) {
  const rd = a.readiness;
  const g = panel(R, "Release readiness", "weighted, every input measured or graded", "");
  chart(g, 150, (x, w, h) => gauge(x, w, h, rd.score, "READINESS / 100"));
  g.insertAdjacentHTML("beforeend", `<table>${rd.components.map(c => `<tr><td>${esc(c.k)}</td><td style="width:90px"><div class="bar"><i style="width:${c.v * 100}%;background:${css(turbo(0.12 + 0.75 * c.v))}"></i></div></td><td class="n">${(c.w * c.v).toFixed(1)}/${c.w}</td><td class="faint">${esc(c.why)}</td></tr>`).join("")}</table>`);
  panel(R, "What blocks release", `${rd.blockers.length} red claims`, rd.blockers.length ? rd.blockers.slice(0, 9).map(b => `<div class="alarm" style="font-size:10.5px">${esc(b.slice(0, 220))}</div>`).join("") : `<div class="ok">Nothing. Every required witness is green.</div>`);
  const cc = panel(R, "Unit cost vs quantity", "setup amortises; cycle and material do not", "");
  chart(cc, 170, (x, w, h) => {
    const C = a.plan.curve, mx = C[0].unit_usd, l0 = Math.log10(C[0].q), l1 = Math.log10(C[C.length - 1].q);
    const X = q => 36 + (Math.log10(q) - l0) / (l1 - l0) * (w - 46), Y = v => h - 18 - v / mx * (h - 30);
    x.strokeStyle = "#141c29"; for (const q of C) { x.beginPath(); x.moveTo(X(q.q), 6); x.lineTo(X(q.q), h - 18); x.stroke(); }
    const layers = [["material_usd", "#8d7bff"], ["cycle_usd", "#38d9f5"], ["cmm_usd", "#ffb547"], ["setup_usd", "#ff4d6a"]];
    let base = C.map(() => 0);
    for (const [k, col] of layers) {
      x.fillStyle = col + "aa"; x.beginPath(); C.forEach((c, i) => i ? x.lineTo(X(c.q), Y(base[i] + c[k])) : x.moveTo(X(c.q), Y(base[i] + c[k])));
      for (let i = C.length - 1; i >= 0; i--) x.lineTo(X(C[i].q), Y(base[i])); x.fill(); base = base.map((b, i) => b + C[i][k]);
    }
    x.fillStyle = "#d7e0ec"; x.font = "9.5px ui-monospace,monospace";
    C.forEach(c => { if ([1, 10, 100, 1000].includes(c.q)) { x.fillText("$" + c.unit_usd.toFixed(0), X(c.q) - 8, Y(c.unit_usd) - 4); x.fillStyle = "#56657a"; x.fillText("q" + c.q, X(c.q) - 8, h - 5); x.fillStyle = "#d7e0ec"; } });
  });
  cc.insertAdjacentHTML("beforeend", `<div class="legend"><span><i style="background:#ff4d6a"></i>setup</span><span><i style="background:#ffb547"></i>inspection</span><span><i style="background:#38d9f5"></i>cycle</span><span><i style="background:#8d7bff"></i>material</span><span class="am">grade S: shop assumptions, editable</span></div>`);
  const tg = panel(R, "Feature price tags", "what each feature costs, @q10 and @q1000", "");
  chart(tg, 14 + a.plan.tags.length * 19, (x, w, h) => bars(x, w, h, a.plan.tags.map((t, i) => ({ k: t.op, v: t.usd_at_q10, t: `$${t.usd_at_q10.toFixed(2)} / $${t.usd_at_q1000.toFixed(2)}`, c: t.opens_setup ? "#ff4d6a" : PAL[i % PAL.length] })), { lw: 100 }));
  tg.insertAdjacentHTML("beforeend", `<p>${a.plan.tags.filter(t => t.opens_setup).map(t => `<b class="rd">${esc(t.op)}</b> opens its own setup (${esc(t.opens_setup)}): it is the most expensive feature at low volume.`).join(" ") || "No feature opens a setup of its own."}</p>`);
  const rk = panel(R, "Risk map", "kernel fragility × blast radius", "");
  chart(rk, 190, (x, w, h) => {
    x.strokeStyle = "#1b2535"; x.strokeRect(30, 6, w - 40, h - 30);
    x.fillStyle = "#ff4d6a14"; x.fillRect(30 + (w - 40) / 2, 6, (w - 40) / 2, (h - 30) / 2);
    x.fillStyle = "#56657a"; x.font = "9px ui-monospace,monospace"; x.fillText("fragility →", w - 80, h - 10); x.save(); x.translate(10, h - 30); x.rotate(-Math.PI / 2); x.fillText("downstream refs →", 0, 0); x.restore();
    const mb = Math.max(...a.blast.map(b => b.refs.length), 1);
    a.blast.forEach((b, i) => { const f = a.fragility.find(z => z.op === b.op), X = 30 + f.fragility * (w - 40), Y = h - 24 - b.refs.length / mb * (h - 36);
      x.fillStyle = PAL[i % PAL.length]; x.shadowColor = x.fillStyle; x.shadowBlur = 10; x.beginPath(); x.arc(X, Y, 4 + b.faces_born / 6, 0, 7); x.fill(); x.shadowBlur = 0; x.fillStyle = "#b8c4d4"; x.fillText(b.op, X + 7, Y - 5); });
  });
  panel(R, "Footprint", "", `<div class="grid3">${tile("stock CO₂e", fmt(a.plan.co2_kg, 2), "kg (primary Al, S)")}${tile("mass", fmt(a.mass.mass_g, 1), "g part")}${tile("@q100", "$" + fmt(a.plan.curve.find(c => c.q === 100).unit_usd, 2), "per part")}</div>`);
  const cmp = Object.values(D.specimens);
  panel(R, "Portfolio", "the same instruments on every part", `<table><tr><th>PART</th><th>READY</th><th>THREAD</th><th>STORY</th><th>SF</th><th>@q100</th></tr>${cmp.map(s => `<tr class="click" data-s="${esc(s.name)}"><td>${esc(s.name)}</td><td class="n">${s.readiness.score.toFixed(0)}</td><td class="n">${(s.thread.index * 100).toFixed(0)} %</td><td>${esc(s.best_hypothesis)}</td><td class="n">${fmt(s.cae.sf, 2)}</td><td class="n">$${fmt(s.plan.curve.find(c => c.q === 100).unit_usd, 2)}</td></tr>`).join("")}</table>`);
  R.querySelectorAll("tr[data-s]").forEach(tr => tr.onclick = () => setSpec(tr.dataset.s));
}

function rightWall(R) {
  const a = D.wall;
  const g = panel(R, "IFC is a graph, not a tree", `${a.graph.nodes.length} entities · ${a.graph.edges.length} #refs`, "");
  const idx = new Map(a.graph.nodes.map((n, i) => [n.id, i]));
  const CC = { spatial: "#38d9f5", product: "#ffb547", relationship: "#e05cff", property: "#3ee38a", geometry: "#56657a", unit: "#8d7bff" };
  chart(g, 300, (x, w, h) => forceGraph(x, w, h, a.graph.nodes, a.graph.edges.map(([s, t]) => [idx.get(s), idx.get(t)]).filter(e => e[1] != null), n => CC[n.cat], { r: n => n.cat === "product" ? 6 : n.cat === "relationship" ? 4.5 : n.cat === "spatial" ? 5 : 2.5, rep: 140, len: 14, label: n => ["product", "spatial", "relationship"].includes(n.cat) ? n.cls.replace("IFC", "").replace("RELCONTAINEDINSPATIALSTRUCTURE", "RELCONTAINED") : "" }));
  g.insertAdjacentHTML("beforeend", `<div class="legend">${Object.entries(CC).map(([k, v]) => `<span><i style="background:${v}"></i>${k}</span>`).join("")}</div>
    <p>Relationships are first-class objects (magenta). Projecting this onto X3D means choosing which edges become nesting (aggregation, containment → CADLayer/CADAssembly/CADPart) and which become metadata (voids, fills, property sets).</p>`);
  panel(R, "Projection IFC → X3D", "", `<table>${[["IfcBuildingStorey", "CADLayer"], ["IfcBuilding", "CADAssembly"], ["IfcWall / IfcWindow", "CADPart + MetadataSet ifc{GlobalId,class,Psets}"], ["evaluated face", "CADFace"], ["IfcRelVoidsElement", "evaluated (box − box), recorded in x3dcad:hub/tape"], ["IfcRelFillsElement", "metadata on the window CADPart"], ["mm, Z-up", "UNIT length mm + CADPart rotation"]].map(r => `<tr><td>${r[0]}</td><td class="cy">→ ${r[1]}</td></tr>`).join("")}</table>`);
  panel(R, "Evidence", "", `<table>${a.claims.map(c => `<tr><td>${gb(c.grade)}</td><td>${stt(c.status)}</td><td>${esc(c.witness)}<div class="faint" style="font-size:9.5px">${esc(c.detail)}</div></td><td class="n">${c.value == null ? "" : esc(fmt(c.value, 4))}</td></tr>`).join("")}</table>`);
  panel(R, "Quantities", "Qto_WallBaseQuantities", `<div class="grid3">${tile("net volume", fmt(a.mass.volume / 1e9, 3), "m³")}${tile("mass", fmt(a.mass.mass_kg, 0), "kg concrete")}${tile("IFC", (a.ifc_bytes / 1024).toFixed(1), "kB, " + a.graph.nodes.length + " entities")}</div>`);
}

/* ------------------------------------------------------------------ chrome */
function hud() {
  const a = A(), h = $("#hud");
  if (isWall()) { h.innerHTML = `<h4>HUB · WALL</h4><div class="row"><span>IFC sha256</span><b>${esc(a.ifc_sha256.slice(0, 12))}…</b></div><div class="row"><span>CADFaces</span><b>${a.faces.length}</b></div><div class="row"><span>hub.x3d</span><b>${(a.hub_bytes / 1024).toFixed(0)} kB</b></div>`; return; }
  const f = S.sel >= 0 ? a.faces[S.sel] : null, ops = opsOf(a);
  h.innerHTML = `<h4>HUB · ${esc(a.name.toUpperCase())}</h4>
  <div class="row"><span>tape sha256</span><b>${esc(a.tape_sha256.slice(0, 12))}…</b></div>
  <div class="row"><span>STEP AP214</span><b>${(a.step_bytes / 1e6).toFixed(2)} MB · ${esc(a.step_sha256.slice(0, 8))}</b></div>
  <div class="row"><span>B-rep</span><b>${a.faces.length} F · ${a.edges} E</b></div>
  <div class="row"><span>hub.x3d</span><b>${(a.hub_bytes / 1e6).toFixed(2)} MB CADInterchange 4.0</b></div>
  ${f ? `<div style="border-top:1px solid #1b2535;margin-top:5px;padding-top:5px"><div class="row"><span>CADFace</span><b>F${String(S.sel).padStart(3, "0")}</b></div><div class="row"><span>name</span><b>${esc(f.name.slice(0, 26))}</b></div><div class="row"><span>born of</span><b>${esc(ops[f.born])}</b></div><div class="row"><span>area</span><b>${fmt(f.area, 3)} mm²</b></div><div class="row"><span>σvM max</span><b>${fmt(f.vm_max, 1)} MPa</b></div></div>` : `<div class="faint" style="margin-top:4px">hover a face · click to find its CADFace</div>`}`;
}
function kpis() {
  const a = A(), K = $("#kpis");
  if (isWall()) { K.innerHTML = `<div class="kpi">NET VOL<b>${fmt(a.mass.volume / 1e9, 2)} m³</b></div><div class="kpi">ENTITIES<b>${a.graph.nodes.length}</b></div><div class="kpi">EVIDENCE<b>${a.claims.filter(c => c.grade === "C").length} C</b></div>`; return; }
  const col = v => v >= 80 ? "gr" : v >= 50 ? "am" : "rd";
  K.innerHTML = `<div class="kpi">READINESS<b class="${col(a.readiness.score)}">${a.readiness.score.toFixed(0)}</b></div>
  <div class="kpi">THREAD<b class="${col(a.thread.index * 100)}">${a.thread.bound + a.thread.rebound}/${a.thread.total}</b></div>
  <div class="kpi">REAL FEATURES<b class="${col(100 * a.realization.filter(r => r.realized).length / a.realization.length)}">${a.realization.filter(r => r.realized).length}/${a.realization.length}</b></div>
  <div class="kpi">SF<b class="${a.cae.sf >= 2 ? "gr" : "rd"}">${fmt(a.cae.sf, 2)}</b></div>
  <div class="kpi">MASS<b>${fmt(a.mass.mass_g, 1)} g</b></div>
  <div class="kpi">@Q100<b>$${fmt(a.plan.curve.find(c => c.q === 100).unit_usd, 2)}</b></div>`;
}
function modes() {
  const M = $("#modes"); M.innerHTML = "";
  for (const [k, l] of MODES[isWall() ? "wall" : "part"]) { const b = document.createElement("button"); b.textContent = l; b.className = S.mode === k ? "on" : ""; b.onclick = () => { S.mode = k; modes(); faceTexture(); }; M.appendChild(b); }
}
function specimens() {
  const N = $("#specimens"); N.innerHTML = "";
  const list = [...Object.values(D.specimens).map(s => [s.name, s.readiness.score >= 80 ? "#3ee38a" : "#ff4d6a", s.name]), ["wall", "#38d9f5", "wall (IFC)"]];
  for (const [k, c, l] of list) { const b = document.createElement("button"); b.innerHTML = `<i class="dot" style="background:${c};box-shadow:0 0 8px ${c}"></i>${esc(l)}`; b.className = S.spec === k ? "on" : ""; b.onclick = () => setSpec(k); N.appendChild(b); }
}
function setSpec(k) {
  S.spec = k; S.sel = -1; S.selOp = null; S.step = 1e9;
  S.mode = isWall() ? "ifc" : (S.lens === "exec" ? "feature" : S.mode === "ifc" ? "thread" : S.mode);
  buildGeometry(); faceTexture(); specimens(); modes(); left(); right(); hud(); kpis(); scrubber(); showSource(isWall() ? "ifc" : "x3d");
}
function setLens(l) {
  if (l === "guide") { document.body.classList.toggle("guide"); return; }
  document.body.classList.remove("guide");
  S.lens = l; document.querySelectorAll("#lenses button").forEach(b => b.classList.toggle("on", b.dataset.lens === l));
  if (!isWall()) S.mode = { shop: "feature", eng: "thread", exec: "feature" }[l];
  modes(); faceTexture(); right(); left();
}
document.querySelectorAll("#lenses button").forEach(b => b.onclick = () => setLens(b.dataset.lens));
function scrubber() {
  const a = A(), st = $("#step"), n = isWall() ? 0 : a.ops.length - 1;
  st.max = n; st.value = n; $("#scrub").style.display = isWall() ? "none" : "flex"; label();
  function label() { const v = +st.value; $("#steplabel").textContent = isWall() ? "" : `${v + 1}/${n + 1} ${a.ops[v].id} · ${a.timeline[v].faces} faces (+${a.timeline[v].born})`; }
  st.oninput = () => { S.step = +st.value === n ? 1e9 : +st.value; if (+st.value !== n) S.step = +st.value; label(); faceTexture(); };
  $("#play").onclick = () => {
    if (S.playing) return; S.playing = true; let v = 0;
    const tick = () => { st.value = v; S.step = v; label(); faceTexture(); v++; if (v <= n) setTimeout(tick, 1100); else { S.playing = false; S.step = 1e9; faceTexture(); } };
    tick();
  };
}
$("#clipaxis").onchange = e => { S.clipAxis = +e.target.value; };
$("#clipv").oninput = e => { S.clipV = +e.target.value / 1000; };
$("#explode").onchange = e => { S.explode = e.target.checked; faceTexture(); };

/* ------------------------------------------------------------------ field guide */
function guide() {
  const X = D.crosswalk, g = $("#guide");
  g.className = "guide";
  g.innerHTML = `<h1>X3D as the keystone of CAD · CAE · CAM · BIM</h1><div class="faint mono">field guide · authored (grade L) · every failure mode marked “this hub” was measured in this repo</div>
  <div class="thesis">${X.thesis.map(p => `<p>${esc(p)}</p>`).join("")}</div>
  <h2>The layer cake: what people mean when they say “CAD”</h2><div class="cake">${X.layers.map((l, i) => `<div class="lay" style="border-left:3px solid ${PAL[(i + 2) % PAL.length]}"><b>${esc(l.layer)}</b><span class="faint mono">${esc(l.what)}</span><div class="chips">${l.items.map(t => `<span class="chip">${esc(t)}</span>`).join("")}</div></div>`).join("")}</div>
  <h2>Rosetta: one concept, seven encodings</h2><div style="overflow:auto"><table class="ros"><tr><th>concept</th>${X.rosetta_cols.map(c => `<th>${esc(c)}</th>`).join("")}</tr>${X.rosetta.map(r => `<tr>${r.map((c, i) => `<td class="${i === 1 ? "x3d" : ""} ${/^none/.test(c) ? "none" : ""}">${esc(c)}</td>`).join("")}</tr>`).join("")}</table></div>
  <h2>Where X3D falls short for CAD/CAE, and the convention this hub proposes</h2><div class="cards">${X.gaps.map(gp => `<div class="card"><h4>${esc(gp.gap)} <span class="sev">${"▮".repeat(gp.severity)}${"▯".repeat(3 - gp.severity)}</span></h4><p>${esc(gp.why)}</p><p class="cy">→ ${esc(gp.proposal)}</p></div>`).join("")}</div>
  <h2>False friends</h2><table class="ros"><tr><th>word</th><th>one world</th><th>the other world</th></tr>${X.false_friends.map(r => `<tr><td>${esc(r[0])}</td><td>${esc(r[1])}</td><td>${esc(r[2])}</td></tr>`).join("")}</table>
  <h2>Laws</h2>${X.laws.map(l => `<div class="law">${esc(l)}</div>`).join("")}
  <h2>Failure modes, numbered and paid for</h2>${X.failure_modes.map(f => `<div class="fm ${f.src.includes("hub") ? "new" : ""}"><b>${f.n}</b><span class="faint mono">${esc(f.src)}</span><span>${esc(f.name)}</span></div>`).join("")}`;
}

/* ------------------------------------------------------------------ boot */
window.addEventListener("resize", () => { resize(); });
resize(); guide(); setLens("eng"); setSpec("bracket");
(function loop() {
  const now = performance.now();
  if (pickXY && !drag && now - lastPick > 50) { doPick(); lastPick = now; }
  const pulsing = S.step < 1e8 || S.sel >= 0 || S.mode === "stress";
  if (pulsing) faceTextureMaybe();
  draw(); overlay();
  requestAnimationFrame(loop);
})();
let ftLast = 0; function faceTextureMaybe() { /* texture is static per state; pulses run in the shader */ }
