#!/usr/bin/env python3
"""Check direct imports and release-domain ordering against the active product catalog.
The independently built instrumentation contract contributes a leaf outside the Ryo product."""
import os, re, sys
from contract_folders import ACTIVE
from pathlib import Path
from sheet_lines import line_value
ROOT = sys.argv[1] if len(sys.argv) > 1 else os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ORDER = {"domain": ["table", "tree", "symbols", "relations", "operators", "ryoql", "plan", "programs"],
         "application": ["screen", "execute", "project"]}
MAY = {"domain": {"domain"}, "outbound": {"domain", "outbound"}, "languages": {"domain", "outbound"},
       "application": {"domain", "outbound", "application"}, "inbound": {"domain", "outbound", "application"},
       "edges": {"domain", "outbound", "application", "inbound", "languages"}}
manifest = Path(ROOT).resolve().parents[3] / "tools/perf/instrumentation/interface/Cargo.toml"
import tomllib
if tomllib.loads(manifest.read_text())["package"]["name"] != "idiomatic-instrumentation":
    sys.exit(f"{manifest}: shared instrumentation package identity does not match")
crates, imports, fails = {"instrumentation": "tools"}, {}, 0
LANGUAGE_PACKAGES = "python typescript rust go html css markdown json toml".split()
for rel in ACTIVE:
    base = Path(ROOT, rel)
    folder, name = rel.split("/")[0], rel.split("/")[-1]
    crates[name] = folder
    sheet = line_value((base / "sheet.md").read_text(), "IMPORTS")
    brief = line_value((base / "brief.md").read_text(), "MAY IMPORT")
    clean = re.sub(r"\([^()]*\)", "", sheet).strip()
    imports[name] = [] if clean.lower() == "none" else [w.strip() for w in clean.split(",")]
    if not sheet or not brief:
        print(f"{rel}: missing IMPORTS or MAY IMPORT")
        fails += 1
    if name == "benchmarks":
        direct = set(re.findall(r"idiomatic-sh-ryo-([a-z]+)", brief))
        if "idiomatic-instrumentation" in brief:
            direct.add("instrumentation")
        if "the nine languages" in brief:
            direct.update(LANGUAGE_PACKAGES)
    else:
        body = re.sub(r"\([^()]*\)", "", brief).split(";")[0].split(".")[0]
        body = body.replace("the nine languages", "languages").replace(" only", "").strip()
        direct = set() if body.startswith(("no Ryo crate", "nothing in", "none")) else {
            w.strip() for w in body.split(",")}
    if set(imports[name]) != direct:
        print(f"{rel}: IMPORTS {sorted(imports[name])} differs from MAY IMPORT {sorted(direct)}")
        fails += 1
    if folder == "languages" and imports[name] != ["language"]:
        print(f"{rel}: languages require exactly the language contract")
        fails += 1
for name, deps in imports.items():
    if name == "benchmarks":
        continue
    f = crates[name]
    for d in deps:
        d = re.sub(r"[^a-z_]", "", d.lower())
        if not d: continue
        if d not in crates: print(f"{f}/{name}: imports {d}, which has no sheet"); fails += 1; continue
        g = crates[d]
        if g == "tools": continue
        if g not in MAY.get(f, set()): print(f"{f}/{name}: imports {g}/{d}, against the directions"); fails += 1
        elif f == g and f in ORDER and ORDER[f].index(d) >= ORDER[f].index(name):
            print(f"{f}/{name}: imports {d}, which comes after it in the {f} order"); fails += 1
seen, stack = set(), []
def visit(n):
    global fails
    if n in stack: print("cycle: " + " -> ".join(stack[stack.index(n):] + [n])); fails += 1; return
    if n in seen: return
    seen.add(n); stack.append(n)
    for d in imports.get(n, []):
        d = re.sub(r"[^a-z_]", "", d.lower())
        if d in crates: visit(d)
    stack.pop()
for n in imports: visit(n)
print(f"check-graph: {len(crates)} sheets, {fails} failures", file=sys.stderr); sys.exit(1 if fails else 0)
