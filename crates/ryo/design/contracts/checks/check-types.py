#!/usr/bin/env python3
"""check-types.py [CONTRACTS_DIR]: every type defined (pub struct/enum/trait/type) in an api.txt is defined in exactly
one api.txt. Prints each type defined by two sheets. A definition counts when it is at the crate root (`ryo_x::Name`) or
at a hex-layer path of lowercase modules (`ryo_x::inbound::use_cases::scan::interface::ScanUseCase`,
`ryo_x::outbound::corpus::interface::CorpusPort`: TM 28 Nov, use-case traits are never re-exported at the root)."""
import os, re, sys, collections
from pathlib import Path
ROOT = sys.argv[1] if len(sys.argv) > 1 else os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DEF = re.compile(r"^\s*pub (?:struct|enum|trait|type|union) ((?:[A-Za-z0-9_]+::)*)([A-Z][A-Za-z0-9_]*)")
owners = collections.defaultdict(set)
HEX = re.compile(r"^ryo[a-z_]*::(inbound|outbound)::([a-z_][a-z0-9_]*::)+$")
# DOMAIN 28 Nov (bead .107, PATTERN.md): a domain crate's line shows its concept directory and primitive file
# (`ryo_tree::tree_read::interface::TreeRead`, `ryo_tree::tree_read::file_tree::value::FileTree`,
# `ryo_ryoql::check::service::CheckService`), so that path defines too; src/lib.rs re-exports it flat, so it is
# also nameable as `ryo_x::Name`.
PRIMITIVES = "interface|service|types|value|constants|errors|item"
CONCEPT = re.compile(r"^ryo[a-z_]*::([a-z_][a-z0-9_]*::)+(" + PRIMITIVES + r")::$")
CONCEPT_ITEM = re.compile(r"^\s*pub (?:struct|enum|trait|type|union|const|static|fn|macro) (ryo_[a-z_]+)::(?:[a-z_][a-z0-9_]*::)+(?:" + PRIMITIVES + r")::([A-Za-z_][A-Za-z0-9_]*)\b")
for dirpath, _, files in os.walk(ROOT):
    if "api.txt" not in files or "/inputs" in dirpath: continue
    if open(os.path.join(dirpath, "api.txt"), errors="replace").readline().startswith("DROPPED"): continue  # a dropped crate (owner 29 Nov: "crate? delete both.")
    rel = os.path.relpath(dirpath, ROOT)
    section = ""
    for line in open(os.path.join(dirpath, "api.txt"), errors="replace"):
        if line.startswith("# NO LONGER PUBLIC"): break
        if line.lstrip().startswith("#"):
            section = line.upper(); continue
        m = DEF.match(line)
        # a top-level definition is crate::Name; crate::Enum::Variant and Trait::Assoc are not definitions
        if m and re.fullmatch(r"(?:[a-z][a-z0-9_]*::)+", m.group(1)):
            owners[m.group(2)].add(rel)

fails = 0
# second pass (review B1): every ryo_<crate>::Name a listing names must be defined, top level, by some listing
REF = re.compile(r"\b(ryo_[a-z_]+(?:::(?:inbound|outbound)(?:::[a-z_][a-z0-9_]*)+)?)::([A-Z][A-Za-z0-9_]*)\b")
defined = {(m.group(1).rstrip(":"), m.group(2)) for m in []}
tops = set()
# Validate re-exports of the shared tool against its independently signed root API.
neutral_listing = Path(__file__).resolve().parents[5] / "tools/perf/instrumentation/interface/checks/api.txt"
neutral_types = {m[2] for line in neutral_listing.read_text().splitlines()
                 if (m := DEF.match(line)) and m[1] == "instrumentation::"}
nowhere = collections.defaultdict(set)
for dirpath, _, files in os.walk(ROOT):
    if "api.txt" not in files or "/inputs" in dirpath: continue
    if open(os.path.join(dirpath, "api.txt"), errors="replace").readline().startswith("DROPPED"): continue  # a dropped crate (owner 29 Nov: "crate? delete both.")
    lib = None
    for line in open(os.path.join(dirpath, "api.txt"), errors="replace"):
        if line.startswith("# NO LONGER PUBLIC"): break
        h = re.match(r"^# \S+\s+library (ryo_[a-z_]+)", line)
        if h and lib is None: lib = h.group(1)
        # a root re-export `pub use ryo_y::Name` makes `lib::Name` nameable (the language crate's section 4b)
        u = re.match(r"^pub use ryo_[a-z_]+::(?:[a-z_]+::)*([A-Z][A-Za-z0-9_]*)(?: as ([A-Z][A-Za-z0-9_]*))?\s*(?:  \[|$)", line)
        if u and lib: tops.add((lib, u.group(2) or u.group(1)))
        external = re.fullmatch(r"pub use instrumentation::([A-Z]\w*)(?: as ([A-Z]\w*))?", line.strip())
        if external and lib:
            if external[1] in neutral_types:
                tops.add((lib, external[2] or external[1]))
            else:
                nowhere[f"instrumentation::{external[1]}"].add(os.path.relpath(dirpath, ROOT))
        m = re.match(r"^\s*pub (?:struct|enum|trait|type|union|const|static|fn|macro) (ryo_[a-z_]+(?:::(?:inbound|outbound)(?:::[a-z_][a-z0-9_]*)+)?)::([A-Za-z_][A-Za-z0-9_]*)\b", line)
        if m: tops.add((m.group(1), m.group(2)))
        c = CONCEPT_ITEM.match(line)
        if c: tops.add((c.group(1), c.group(2)))
for dirpath, _, files in os.walk(ROOT):
    if "api.txt" not in files or "/inputs" in dirpath: continue
    if open(os.path.join(dirpath, "api.txt"), errors="replace").readline().startswith("DROPPED"): continue  # a dropped crate (owner 29 Nov: "crate? delete both.")
    rel = os.path.relpath(dirpath, ROOT); section = ""
    for line in open(os.path.join(dirpath, "api.txt"), errors="replace"):
        if line.startswith("# NO LONGER PUBLIC"): break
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
