#!/usr/bin/env python3
"""
step_volume.py — an independent, dependency-light volume/area witness for a
monstertruck STEP export.

Why: when the B-rep and the tessellator disagree, you need a third opinion that
does not share code with either. This parses ISO-10303-21 text directly, builds
a triangle soup from each ADVANCED_FACE (outer loop + inner loops, fanned), and
integrates with the divergence theorem using *raw* (non-welded) vertices.

It deliberately does NOT try to be a real STEP importer. It supports what
monstertruck writes: PLANE / B_SPLINE_SURFACE / NURBS polysurface patches whose
loops are polylines of CARTESIAN_POINT through POLY_LOOP, EDGE_LOOP or
VERTEX_LOOP... which, for tessellation-grade truth, is enough.

usage: python3 tools/step_volume.py out/bracket.step
"""
import re
import sys
from collections import defaultdict


def parse(path):
    text = open(path, errors="replace").read()
    body = text.split("DATA;", 1)[1] if "DATA;" in text else text
    # entity table: #123 = TYPE(args);
    ents = {}
    for m in re.finditer(r"#(\d+)\s*=\s*(.*?);", body, re.S):
        ents[int(m.group(1))] = m.group(2).strip()
    return ents


def num_args(s):
    """Split a STEP argument list at top level."""
    out, depth, cur = [], 0, ""
    for ch in s:
        if ch == "(":
            depth += 1
        elif ch == ")":
            depth -= 1
        if ch == "," and depth == 0:
            out.append(cur.strip())
            cur = ""
        else:
            cur += ch
    out.append(cur.strip())
    return out


def refs(s):
    return [int(x) for x in re.findall(r"#(\d+)", s)]


def cartesian(ents, i):
    s = ents.get(i)
    if not s or not s.upper().startswith("CARTESIAN_POINT"):
        return None
    args = num_args(s[s.index("(") + 1: s.rindex(")")])
    nums = re.findall(r"[-+0-9.eE]+", ",".join(args[1:]))
    return tuple(float(x) for x in nums[:3])


def point_of(ents, i):
    """Follow VERTEX_POINT -> CARTESIAN_POINT."""
    s = ents.get(i, "")
    if s.upper().startswith("VERTEX_POINT"):
        r = refs(s)
        return cartesian(ents, r[0]) if r else None
    return cartesian(ents, i)


def edge_points(ents, i):
    """Points along an EDGE_CURVE, following ORIENTED_EDGE in both directions."""
    s = ents.get(i, "")
    u = s.upper()
    if u.startswith("ORIENTED_EDGE"):
        # ORIENTED_EDGE(name, *, *, edge_element, orientation)
        r = refs(s)
        pts = edge_points(ents, r[0]) if r else []
        if len(r) >= 2 and re.search(r"\.F\.\s*\)?\s*$", s):
            pts = list(reversed(pts))
        return pts
    if u.startswith("ORIENTED_FACE_EDGE"):
        r = refs(s)
        return edge_points(ents, r[0]) if r else []
    if not u.startswith("EDGE_CURVE"):
        return []
    r = refs(s)
    pts = []
    if len(r) >= 2:
        a, b = point_of(ents, r[0]), point_of(ents, r[1])
        if a:
            pts.append(a)
        if len(r) >= 3:
            cs = ents.get(r[2], "")
            for cp in refs(cs):
                p = cartesian(ents, cp)
                if p:
                    pts.append(p)
        if b:
            pts.append(b)
    return pts


def loop_points(ents, i):
    s = ents.get(i, "")
    u = s.upper()
    if u.startswith("VERTEX_LOOP"):
        r = refs(s)
        p = point_of(ents, r[0]) if r else None
        return [p, p, p] if p else []
    if u.startswith(("EDGE_LOOP", "POLY_LOOP", "PATH")):
        pts = []
        for r in refs(s):
            sub = edge_points(ents, r)
            if not sub:
                continue
            if pts and sub and pts[-1] == sub[0]:
                sub = sub[1:]
            pts.extend(sub)
        return pts
    return []


def main():
    if len(sys.argv) < 2:
        print(__doc__)
        sys.exit(1)
    ents = parse(sys.argv[1])
    faces = 0
    area = 0.0
    volume = 0.0
    skipped = 0
    for i, s in ents.items():
        if not s.upper().startswith(("ADVANCED_FACE", "FACE_SURFACE")):
            continue
        r = refs(s)
        if not r:
            continue
        bounds = [ents.get(b, "") for b in r[:-1]]
        loops = []
        for b in bounds:
            bb = b.upper()
            if bb.startswith(("FACE_BOUND", "FACE_OUTER_BOUND")):
                br = refs(b)
                if br:
                    # the .T./.F. flag is the last argument
                    is_outer = bb.startswith("FACE_OUTER_BOUND") or bool(
                        re.search(r"\.T\.\s*\)\s*$", b)
                    )
                    loops.append((is_outer, loop_points(ents, br[0])))
        if not any(pts for _, pts in loops):
            skipped += 1
            continue
        faces += 1
        # triangulate every loop with a fan from its first point, then let the
        # inner loops subtract by winding (we reverse their order)
        for is_outer, pts in loops:
            pts = [p for p in pts if p]
            if len(pts) < 3:
                continue
            seq = pts if is_outer else list(reversed(pts))
            for k in range(1, len(seq) - 1):
                a, b, c = seq[0], seq[k], seq[k + 1]
                volume += (
                    a[0] * (b[1] * c[2] - b[2] * c[1])
                    - a[1] * (b[0] * c[2] - b[2] * c[0])
                    + a[2] * (b[0] * c[1] - b[1] * c[0])
                ) / 6.0
                ux, uy, uz = b[0] - a[0], b[1] - a[1], b[2] - a[2]
                vx, vy, vz = c[0] - a[0], c[1] - a[1], c[2] - a[2]
                cx, cy, cz = uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx
                area += 0.5 * (cx * cx + cy * cy + cz * cz) ** 0.5
    print(f"{sys.argv[1]}")
    print(f"  ADVANCED_FACE parsed : {faces}  (skipped, no polyline loop: {skipped})")
    print(f"  signed volume        : {volume:.3f}   <- sign tells you the winding convention")
    print(f"  |volume|             : {abs(volume):.3f}")
    print(f"  summed loop area     : {area:.3f}  (upper bound: counts both faces of a sheet)")


if __name__ == "__main__":
    main()
