#!/usr/bin/env python3
"""check-types.py [CONTRACTS_DIR]: every type defined (pub struct/enum/trait/type) in an api.txt is defined in exactly
one api.txt. Prints each type defined by two sheets."""
import os, re, sys, collections
ROOT = sys.argv[1] if len(sys.argv) > 1 else os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DEF = re.compile(r"^\s*pub (?:struct|enum|trait|type|union) ((?:[A-Za-z0-9_]+::)*)([A-Z][A-Za-z0-9_]*)")
owners = collections.defaultdict(set)
for dirpath, _, files in os.walk(ROOT):
    if "api.txt" not in files or "/inputs" in dirpath: continue
    rel = os.path.relpath(dirpath, ROOT)
    section = ""
    for line in open(os.path.join(dirpath, "api.txt"), errors="replace"):
        if line.lstrip().startswith("#"):
            section = line.upper(); continue
        m = DEF.match(line)
        # a top-level definition is crate::Name; crate::Enum::Variant and Trait::Assoc are not definitions
        if m and m.group(1).count("::") == 1 and "NO LONGER PUBLIC" not in section: owners[m.group(2)].add(rel)
fails = 0
# second pass (review B1): every ryo_<crate>::Name a listing names must be defined, top level, by some listing
REF = re.compile(r"\b(ryo_[a-z_]+)::([A-Z][A-Za-z0-9_]*)\b")
defined = {(m.group(1).rstrip(":"), m.group(2)) for m in []}
tops = set()
for dirpath, _, files in os.walk(ROOT):
    if "api.txt" not in files or "/inputs" in dirpath: continue
    for line in open(os.path.join(dirpath, "api.txt"), errors="replace"):
        m = re.match(r"^\s*pub (?:struct|enum|trait|type|union|const|static|fn|macro) (ryo_[a-z_]+)::([A-Za-z_][A-Za-z0-9_]*)\b", line)
        if m: tops.add((m.group(1), m.group(2)))
nowhere = collections.defaultdict(set)
for dirpath, _, files in os.walk(ROOT):
    if "api.txt" not in files or "/inputs" in dirpath: continue
    rel = os.path.relpath(dirpath, ROOT); section = ""
    for line in open(os.path.join(dirpath, "api.txt"), errors="replace"):
        if line.lstrip().startswith("#"): section = line.upper(); continue
        if "NO LONGER PUBLIC" in section: continue
        body = line.split("  [")[0]
        for m in REF.finditer(body):
            if (m.group(1), m.group(2)) not in tops: nowhere[f"{m.group(1)}::{m.group(2)}"].add(rel)
for t, rels in sorted(nowhere.items()):
    print(f"{t}: named in {', '.join(sorted(rels))}, defined by no listing"); fails += 1
for t, rels in sorted(owners.items()):
    if len(rels) > 1: print(f"{t}: defined in {', '.join(sorted(rels))}"); fails += 1
print(f"check-types: {len(owners)} types, {fails} defined twice", file=sys.stderr); sys.exit(1 if fails else 0)
