#!/usr/bin/env python3
"""Inline a bridge run into a single self-contained HTML file.

The control plane is normally served over HTTP and `fetch`es `out/run.json` and
`out/mesh.json`. That is the right shape for tinkering: re-run the bridge, hit
reload, see the new part.

But a page with no network — a sandboxed preview iframe, an email attachment, a
USB stick — cannot fetch its own neighbours. So this tool bakes the two JSON
documents into the page as `<script type="application/json">` blocks and patches
the loader to read them instead. Same renderer, same numbers, no server.

    python3 tools/inline.py control-plane.html out/ out/control-plane.inlined.html

If a document is missing the page still loads and says which one is missing;
a fallback must say so (Loom law 40).
"""
import json
import pathlib
import sys


def main() -> int:
    if len(sys.argv) != 4:
        print(__doc__)
        return 2
    html_path = pathlib.Path(sys.argv[1])
    run_dir = pathlib.Path(sys.argv[2])
    out_path = pathlib.Path(sys.argv[3])

    html = html_path.read_text(encoding="utf-8")
    payload = {}
    for name, key in (("run.json", "run"), ("mesh.json", "mesh"), ("loom.json", "loom")):
        p = run_dir / name
        if p.exists():
            try:
                payload[key] = json.loads(p.read_text(encoding="utf-8"))
            except json.JSONDecodeError as e:
                print(f"!! {p} is not valid JSON: {e}")
                print("   (a bridge mid-write leaves a truncated file; re-run it)")
                return 1
        else:
            payload[key] = None

    blob = json.dumps(payload, separators=(",", ":"))
    # `</script>` inside JSON would close the block early; escape the slash.
    blob = blob.replace("</", "<\\/")

    inline = (
        '<script id="bridge-data" type="application/json">' + blob + "</script>\n"
    )

    # Patch the loader: read the inline block when it is present.
    old = '  try {\n    const [run, mesh] = await Promise.all(['
    if old not in html:
        print("!! could not find the loader to patch; the HTML changed shape")
        return 1
    new = (
        '  const inline = document.getElementById("bridge-data");\n'
        '  if (inline) {\n'
        '    const baked = JSON.parse(inline.textContent);\n'
        '    if (baked.run) {\n'
        '      DATA = baked.run; MESH = baked.mesh; buildMeshModel();\n'
        '      document.getElementById("t-state").textContent = "BAKED (no live server)";\n'
        '      document.getElementById("led").className = "ok";\n'
        '      renderAll(); return;\n'
        '    }\n'
        '  }\n'
        '  try {\n    const [run, mesh] = await Promise.all(['
    )
    patched = html.replace(old, new, 1)
    patched = patched.replace(
        '<script>\n"use strict";', '<script>\n"use strict";', 1
    )
    patched = patched.replace("</body>", inline + "</body>", 1)

    out_path.write_text(patched, encoding="utf-8")
    kb = out_path.stat().st_size / 1024
    have = ", ".join(k for k, v in payload.items() if v is not None)
    print(f"wrote {out_path} ({kb:.0f} KB) with inlined: {have}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
