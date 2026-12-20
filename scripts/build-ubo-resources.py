#!/usr/bin/env python3
"""Build adblock-rust resources (uBlock Origin's scriptlets and redirect resources) from a uBlock
Origin checkout, by reading the source as text: nothing from the checkout is executed.

Without these, every `##+js(...)` and `$redirect` rule in the filter lists is inert (that is how
YouTube and anti-adblock walls are handled). uBO's code style makes the extraction reliable: each
function is top level (`function name(` at column 0, closed by `}` at column 0) and each scriptlet
is declared by a `registerScriptlet(fn, { name: '...', ... });` block.

Top-level classes (used as dependencies) are extracted the same way.

Usage: build-ubo-resources.py <uBlock checkout> <out.json>
"""
import base64, json, re, sys
from pathlib import Path

ubo, out = Path(sys.argv[1]), Path(sys.argv[2])
res_dir = ubo / "src/js/resources"

functions = {}  # identifier -> source text
sources = sorted(res_dir.glob("*.js"))
# Helpers imported from outside the folder (e.g. '../urlskip.js').
for f in list(sources):
    for rel in re.findall(r"from\s+'(\.\./[^']+)'", f.read_text(encoding="utf-8")):
        q = (f.parent / rel).resolve()
        if q.is_file() and q not in sources:
            sources.append(q)
for f in sources:
    lines = f.read_text(encoding="utf-8").split("\n")
    i = 0
    while i < len(lines):
        m = re.match(r"(?:export\s+)?(?:(?:async\s+)?function\s*\*?\s*([A-Za-z_$][\w$]*)\s*\(|class\s+([A-Za-z_$][\w$]*)\b)", lines[i])
        if m:
            j = i
            while j < len(lines) and lines[j] != "}":
                j += 1
            src = "\n".join(lines[i:j + 1])
            functions[m.group(1) or m.group(2)] = re.sub(r"^export\s+", "", src)
            i = j
        i += 1

registrations = []  # (identifier, details text)
for f in sorted(res_dir.glob("*.js")):
    text = f.read_text(encoding="utf-8")
    for m in re.finditer(r"^registerScriptlet\(\s*([A-Za-z_$][\w$]*)\s*,\s*\{(.*?)^\}\);", text, re.S | re.M):
        registrations.append((m.group(1), m.group(2)))

def strings(s):
    return re.findall(r"'([^']*)'", s)

def field(details, key):
    m = re.search(rf"^\s*{key}\s*:\s*(\[.*?\]|'[^']*'|true|false)", details, re.S | re.M)
    return m.group(1) if m else None

name_of = {}
for ident, details in registrations:
    name_of[ident] = strings(field(details, "name"))[0]

resources = []
for ident, details in registrations:
    if ident not in functions:
        sys.exit(f"function {ident} not found")
    name = name_of[ident]
    deps = []
    for d in re.findall(r"[A-Za-z_$][\w$]*|'[^']*'", (field(details, "dependencies") or "[]").strip("[]")):
        deps.append(d.strip("'") if d.startswith("'") else name_of[d])
    r = {
        "name": name,
        "aliases": strings(field(details, "aliases") or "[]"),
        # "x.js" scriptlets are injectable; "x.fn" helpers are only dependencies.
        "kind": {"mime": "application/javascript" if name.endswith(".js") else "fn/javascript"},
        "content": base64.b64encode(functions[ident].encode()).decode(),
        "dependencies": deps,
    }
    if field(details, "requiresTrust") == "true":
        r["permission"] = 1
    resources.append(r)

# Redirect resources: src/js/redirect-resources.js maps file names to aliases.
mime = {"gif": "image/gif", "png": "image/png", "js": "application/javascript", "html": "text/html", "txt": "text/plain",
        "mp3": "audio/mp3", "mp4": "video/mp4", "json": "application/json", "xml": "text/xml", "css": "text/css"}
redir = (ubo / "src/js/redirect-resources.js").read_text(encoding="utf-8")
for m in re.finditer(r"\[\s*'([^']+)'\s*,\s*\{(.*?)\}\s*\]", redir, re.S):
    fname, props = m.group(1), m.group(2)
    p = ubo / "src/web_accessible_resources" / fname
    if not p.is_file():
        continue
    a = re.search(r"alias\s*:\s*(\[.*?\]|'[^']*')", props, re.S)
    resources.append({"name": fname, "aliases": strings(a.group(1)) if a else [],
                      "kind": {"mime": mime.get(fname.rsplit(".", 1)[-1], "application/octet-stream")},
                      "content": base64.b64encode(p.read_bytes()).decode()})

out.write_text(json.dumps(resources))
print(f"{len(resources)} resources ({len(registrations)} scriptlets) -> {out}")
