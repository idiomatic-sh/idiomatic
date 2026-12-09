#!/usr/bin/env python3
"""check-files.py [CONTRACTS_DIR]: review check D2 (REVIEW-CHECKLIST.md; bead ryo-fmx3.1.13.23.4.133). Prints one line per
destination file whose name is not a primitive, and nothing when every file is one (exit 1 on a failure, 0 when clean).

For each domain target, compare its source destinations with the complete first tree of its spec.
For other namespaces read every destination path of every `moves.tsv` (column `destination_path`), and every file of every sheet's section
5t "Files" list (a tree in a fence, or bullets of backticked paths). Owner, 28 Nov: "file names are design primitives";
PATTERN.md sections 1-3: concepts, values and items are directories, files are named only by their primitive.

A file under a crate's `src/` passes when its name is one of:
- the primitives of PATTERN.md section 2: interface.rs service.rs types.rs value.rs constants.rs errors.rs item.rs;
- the companions of PATTERN.md section 2: `<anything>_test.rs` (outside a test group), fixtures.rs, any file under a
  `fixtures/` directory (fixtures/contract.rs, fixtures/fake.rs, the concept spec's fixtures/{group}.rs);
- test groups, ONE rule (RECONCILE 29 Nov, bead ryo-fmx3.1.13.23.4.164; Tastemaker `test-group-namespace`,
  `test-directory-layout`, `orphan-rust-files`): a group is a directory `<x>_test/<group>/` whose test is `test.rs` and
  whose fixtures are `fixtures.rs`, declared by its module file `<x>_test/<group>.rs` (mod lines only, the directory beside
  it); nested groups the same. Under a `*_test/` directory any other name fails (`<x>_test/<group>.rs` holding tests,
  `<x>_test/<group>_test.rs`). The rule is read from every `moves.tsv` and every `tests.tsv` destination;
- the crate root src/lib.rs or src/main.rs;
- a module file `<dir>.rs` with a directory `<dir>/` beside it (in the moves or the sheet's list; a placeholder such as
  `<item>.rs` counts as one), which the sheet does not describe as holding anything but `mod` lines;
- src/cases.rs, the case-table harness (the `domain` 0.1.0 and `concept` 0.2.0 specs);
- outside `domain/` only (nu-hex 0.4.0 and the Ryo `language` spec's readers, checklist D1): use_case.rs factory.rs
  adapter.rs schemas.rs acceptance.rs acceptance.feature composition.rs, and an adapter's 0.4.0 roles writer.rs,
  connection.rs and settings.rs under `adapters/<x>/` (RECONCILE 29 Nov: benchmarks' REVIEW 29 Nov item 7);
- in `edges/` only (the `cli` 0.12, `command` 0.2, `entry` 0.1 and `sdk` 0.1 specs, checklist D1): command.rs
  composition.rs connections.rs entry.rs macros.rs contract.rs, and the cli spec's fixed files src/edge.rs,
  src/languages.rs, src/outcome.rs, src/outcome/remedy.rs, src/output.rs, src/output/{dry_run,pager,progress}.rs,
  src/resources.rs, src/timings.rs, src/timings/phases.rs; the `cli` spec's `resource` template `src/resources/{resource}.rs`
  (its `mod` lines, its `*Command` enum and `run`) and `command-module` `src/resources/{resource}/{command}.rs`, and the
  `sdk` spec's `resource` template `src/resources/{resource}.rs` (its `mod` lines and its resource's `pub use` lines): a
  resource file's contents are the spec's, not judged as a module file's (RECONCILE 29 Nov: cli's and the SDK's REVIEW 29
  Nov items 4 and 3).
Out of D2's scope (not printed): manifests and packaging files (Cargo.toml, Cargo.lock, package.json, pyproject.toml,
tastemaker.toml, benchmark.toml, README.md, LICENSE), files outside a crate's `src/` (tests/, benches/, benchmarks/ data,
workspace configuration, docs, Tastemaker assets; a sheet's `benches/..`, `tests/..` or `benchmarks/..` path is one), whole-directory
globs outside src/, dropped rows (`-`) and the dropped crate inbound/describe (owner, 29 Nov:
"crate? delete both."; its folder is kept as the record).
A non-domain sheet with no section 5t "Files" list is printed once (the reviewer has nothing to check D2 against)."""
import glob, os, re, sys, subprocess
from pathlib import Path
from contract_folders import ACTIVE, domain_tree
from source_checkout import REPO
from functools import cache

ROOT = sys.argv[1] if len(sys.argv) > 1 else os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PRIMITIVES = {"interface.rs", "service.rs", "types.rs", "value.rs", "constants.rs", "errors.rs", "item.rs", "fixtures.rs"}
NU_HEX = {"use_case.rs", "factory.rs", "adapter.rs", "schemas.rs", "acceptance.rs", "acceptance.feature",
          "composition.rs"}
EDGE_ROLES = {"command.rs", "composition.rs", "connections.rs", "entry.rs", "macros.rs", "contract.rs"}
ADAPTER_ROLES = {"writer.rs", "connection.rs", "settings.rs"}   # nu-hex 0.4.0 adapter roles, under adapters/<x>/
DROPPED = ("inbound/describe",)                                 # owner, 29 Nov: "crate? delete both." (folder kept)
OUTSIDE_SRC = ("benches", "tests", "benchmarks")
CLI_FIXED = {"edge.rs", "languages.rs", "outcome.rs", "outcome/remedy.rs", "output.rs", "output/dry_run.rs",
             "output/pager.rs", "output/progress.rs", "resources.rs", "timings.rs", "timings/phases.rs"}
CRATE_ROOTS = {"lib.rs", "main.rs"}
MANIFESTS = {"Cargo.toml", "Cargo.lock", "package.json", "pyproject.toml", "tastemaker.toml", "benchmark.toml",
             "README.md", "LICENSE"}
MOD_LINE = re.compile(r"^(#\[cfg\(.*?\)\]\s*)*(pub(\([a-z]+\))?\s+)?mod(\s+[a-z_0-9<>]+)?$")


def expand(text):
    """`a/{b,c}.rs` -> [`a/b.rs`, `a/c.rs`], recursively; commas inside braces only."""
    m = re.search(r"\{([^{}]*)\}", text)
    if not m:
        return [text]
    out = []
    for part in m.group(1).split(","):
        out += expand(text[:m.start()] + part.strip() + text[m.end():])
    return out


def split_dest(cell):
    """A moves.tsv destination cell: comma-separated paths (outside braces), each maybe brace-expanded, prose after
    the first space dropped."""
    paths, depth, cur = [], 0, ""
    for ch in cell:
        if ch == "{": depth += 1
        elif ch == "}": depth -= 1
        if ch == "," and depth == 0:
            paths.append(cur); cur = ""
        else:
            cur += ch
    paths.append(cur)
    out = []
    for p in paths:
        p = p.strip()
        # prose after the path ("... and every <dir>.rs module file of the tree"): keep up to the first space not in braces
        depth, end = 0, len(p)
        for i, ch in enumerate(p):
            if ch == "{": depth += 1
            elif ch == "}": depth -= 1
            elif ch == " " and depth == 0:
                end = i; break
        out += expand(p[:end])
    return out


def crate_split(path):
    """(crate key, path under src/) or None when the path is not under a crate's src/."""
    m = re.match(r"^(.*?/)?src/(.+)$", path)
    if not m:
        return None
    return (m.group(1) or ""), m.group(2)


def namespace(crate, sheet_dir):
    for ns in ("domain", "edges"):
        if f"/crates/{ns}/" in "/" + crate or sheet_dir.startswith(ns + "/"):
            return ns
    return "other"


def judge(rel, dirs, ns, mod_note):
    """None when `rel` (a path under src/) is a primitive, else the reason."""
    name = os.path.basename(rel)
    parts = rel.split("/")
    if rel in CRATE_ROOTS:
        return None
    if "fixtures" in parts[:-1]:
        return None
    in_group = any(p.endswith("_test") for p in parts[:-1])
    if in_group and name.endswith(".rs"):
        if name in ("test.rs", "fixtures.rs"):
            return None
        if name.endswith(".rs") and has_dir(rel, dirs) and not name.endswith("_test.rs"):
            return None if mod_note and mod_note_ok(mod_note) else "test group module needs mod-only evidence"
        return "a test group's file: the one rule is `<x>_test/<group>/test.rs` (fixtures `fixtures.rs`), declared by the module file `<x>_test/<group>.rs`"
    if name in PRIMITIVES or name.endswith("_test.rs"):
        return None
    if rel == "cases.rs":
        return None
    if ns != "domain" and name in NU_HEX:
        return None
    if ns == "edges" and (name in EDGE_ROLES or rel in CLI_FIXED):
        return None
    if ns != "domain" and name in ADAPTER_ROLES and len(parts) >= 3 and parts[-3] == "adapters":
        return None
    if ns == "edges" and len(parts) in (2, 3) and parts[0] == "resources" and name.endswith(".rs"):
        return None   # the cli spec's `resource` and `command-module`, the sdk spec's `resource`
    if name.endswith(".rs") and (name.startswith("<") or has_dir(rel, dirs)):
        if mod_note is None:
            return "module file needs a mod-only declaration beside its sheet entry"
        if not mod_note_ok(mod_note):
            return f"module file holds more than mod lines per the sheet ({mod_note.strip()[:80]})"
        return None
    if name.endswith(".rs") or name.endswith(".feature"):
        if name.endswith(".rs"):
            return "not a primitive file name, and no directory of that name beside it (a file named by its concept)"
        return "not a primitive file name"
    return None  # data files under src/ (fixtures data, snapshots) are not D2's


def has_dir(rel, dirs):
    """`a/b/x.rs` is a module file when the crate (or the sheet) shows a directory `x/` under `a/b/`, or, for a sheet's
    relative paths, any directory named `x`; a placeholder directory `<name>/` under `a/b/` stands for every name."""
    parent, stem = os.path.dirname(rel), os.path.basename(rel)[:-3]
    full, names, holders = dirs
    if rel[:-3] in full or stem in names:
        return True
    return parent in holders


def mod_note_ok(note):
    """The sheet's words beside a module file: none, a tag, words naming mod lines or module files, or backticked
    `mod` statements only (a `pub use`, a type or a function is more than mod lines)."""
    note = re.sub(r"\[(changed|new|main|perf|133)\b[^\]]*\]", "", note)
    note = re.sub(r"\s*\((?:[\w/-]+\.(?:md|tsv)|fixtures behind)[^)]*\)\s*$", "", note.strip())
    raw_parts = [part.strip() for part in note.split(";") if part.strip()]
    if raw_parts and all(MOD_LINE.fullmatch(part) for part in raw_parts):
        return True
    code = re.findall(r"`([^`]*)`", note)
    if code:
        parts = [p.strip() for c in code for p in c.split(";")]
        return all(not p or MOD_LINE.fullmatch(p) for p in parts)
    words = re.sub(r"\[[^\]]*\]", "", note).strip(" .:").lower()
    words = re.sub(r"\bpub\(crate\)", "pub", words)
    if re.fullmatch(r"(?:pub )?mod lines(?: only)?(?: of [\w/ .-]+|, one per [\w .-]+)?", words):
        return True
    return bool(re.fullmatch(r"(?:module file[,;:]?\s*)?(?:(?:only )?(?:pub )?mod (?:lines|declarations)(?: only)?"
                             r"|mod[- ]only(?: module file)?)", words))


@cache
def revision_paths(revision):
    args = ["git", "-C", REPO, "ls-tree", "-r", "--name-only", revision]
    return subprocess.check_output(args, text=True).splitlines()


def destinations(rev, source, dest):
    if "*" not in dest or not re.search(r"(?:^|/)src/", dest):
        return [dest]
    result = []
    wildcards = re.compile(r"\*\*|\*")
    for pattern in expand(source):
        pieces = wildcards.split(pattern)
        stars = wildcards.findall(pattern)
        if len(stars) != len(wildcards.findall(dest)):
            raise ValueError(f"ambiguous destination wildcard mapping {source} -> {dest}")
        expr = re.escape(pieces[0])
        for star, literal in zip(stars, pieces[1:]):
            expr += ("(.*)" if star == "**" else "([^/]*)") + re.escape(literal)
        regex = re.compile(expr)
        for path in revision_paths(rev):
            match = regex.fullmatch(path)
            if match:
                groups = iter(match.groups())
                result.append(wildcards.sub(lambda _: next(groups), dest))
    if not result:
        raise ValueError(f"unmatched move {rev}:{source} -> {dest}")
    return result


def moves_entries(path):
    hdr, out = None, []
    with open(path) as fh:
        for n, line in enumerate(fh, 1):
            cells = line.rstrip("\n").split("\t")
            if "destination_path" in cells:
                hdr = cells.index("destination_path"); continue
            if hdr is None or len(cells) <= hdr:
                continue
            cell = cells[hdr].strip()
            if not cell or cell == "-" or "dropped" in cells:
                continue   # a tests.tsv row the owner dropped names no file to write
            for p in split_dest(cell):
                out.extend((n, dst) for dst in destinations(cells[0], cells[1], p))
    return out


def section_5t(path):
    """Lines of the sheet's section 5t "Files" part, with their line numbers."""
    lines = open(path).read().split("\n")
    out, on, files = [], False, False
    for i, l in enumerate(lines, 1):
        if re.match(r"^### 5t\.", l):
            on, files = True, False; continue
        if on and re.match(r"^##+ ", l):
            on = False
        if on:
            if re.match(r"^\*\*Files\b", l):
                files = True
            elif files and re.match(r"^\*\*[A-Z]", l):
                files = False
            if files:
                out.append((i, l))
    return out


TREE = re.compile(r"^((?:│   |    |│\xa0\xa0 )*)(?:├── |└── )(.*)$")


def sheet_entries(path):
    """[(line, path under src/ or as written, note)] from a section 5t Files list."""
    body = section_5t(path)
    out, fence, root, stack = [], False, "", []
    for n, l in body:
        if l.strip().startswith("```"):
            fence = not fence; stack = []; continue
        if fence:
            m = TREE.match(l)
            if not m:
                s = l.strip()
                if s.endswith("/") and not s.startswith("│"):
                    root = s
                continue
            depth = len(m.group(1)) // 4
            rest = m.group(2)
            mm = re.match(r"^(\S+(?:\{[^}]*\})?\S*)\s*(.*)$", rest)
            name, note = mm.group(1), mm.group(2)
            if note.startswith("#"):
                note = note[1:]
            stack = stack[:depth]
            if name.endswith("/"):
                stack.append(name.rstrip("/")); continue
            prefix = "/".join(stack)
            for e in expand(name):
                full = root + (prefix + "/" if prefix else "") + e
                # a name like `collections/rewrites.rs` also opens its parent dirs
                out.append((n, full, note if e.endswith(".rs") and "{" not in name else None))
            # a name like `logical_program/{value.rs, ...}` implies the directory `logical_program/`
        else:
            # bullets: backticked tokens ending in a file name; a relative `x/y.rs` hangs off the last `src/...` token
            last_dir = ""
            for m in re.finditer(r"`([^`\s]+\.(?:rs|feature))`", l):
                tok = m.group(1)
                after = l[m.end():]
                note = None
                mm = re.match(r"^\s*(?:\(([^)]*)\)|:\s*`([^`]*)`)", after)
                if mm:
                    note = mm.group(1) if mm.group(1) is not None else mm.group(2)
                if re.match(r"^,\s*each with\b", after):
                    note = "EACH-WITH"
                for e in expand(tok):
                    if e.split("/")[0] in OUTSIDE_SRC:
                        continue   # a crate's benches/, tests/ or benchmarks/: outside src/, not D2's
                    if e.startswith("src/"):
                        last_dir = os.path.dirname(e)
                        out.append((n, e, note))
                    elif "/" in e and last_dir:
                        # `scan/use_case.rs` after `src/inbound/use_cases/scan.rs`: anchor on the shared first segment
                        head = e.split("/")[0]
                        segs = last_dir.split("/")
                        anchor = last_dir
                        if head in segs:
                            anchor = "/".join(segs[:segs.index(head)])
                        out.append((n, anchor + "/" + e, note))
                    else:
                        out.append((n, e, note))
    return out


def main():
    fails = []
    rows = []    # (where, crate, rel, ns, note)
    domain_paths = {}
    for folder in sorted(name for name in ACTIVE if name.startswith("domain/")):
        spec = Path(ROOT) / folder / "spec.md"
        files, directories = domain_tree(spec)
        name = spec.parent.name
        kernel_pkg = "crates/ryo/crates/kernel/table/interface/" if name == "table" else f"crates/ryo/crates/kernel/{name}/"
        legacy_pkg = f"crates/ryo/crates/domain/idiomatic-sh-ryo-{name}/"
        domain_paths[kernel_pkg] = files | directories
        domain_paths[legacy_pkg] = files | directories
    for mv in sorted(glob.glob(os.path.join(ROOT, "**", "moves.tsv"), recursive=True)
                     + glob.glob(os.path.join(ROOT, "**", "tests.tsv"), recursive=True)):
        sheet_dir = os.path.relpath(os.path.dirname(mv), ROOT)
        if sheet_dir.startswith(DROPPED):
            continue
        for n, p in moves_entries(mv):
            cs = crate_split(p)
            if not cs:
                continue
            crate, rel = cs
            if crate in domain_paths:
                if ("src/" + rel).rstrip("/") not in domain_paths[crate]:
                    fails.append(f"{os.path.relpath(mv, ROOT)}:{n}: {p} is outside the domain spec's first tree")
                continue
            rows.append((f"{os.path.relpath(mv, ROOT)}:{n}", crate, rel, namespace(crate, ""), None))
    for sh in sorted(glob.glob(os.path.join(ROOT, "**", "sheet.md"), recursive=True)):
        sheet_dir = os.path.relpath(os.path.dirname(sh), ROOT)
        if sheet_dir.startswith(DROPPED):
            continue
        if sheet_dir.split("/")[0] not in ("domain", "application", "outbound", "inbound", "edges", "languages",
                                            "benchmarks"):
            continue
        if sheet_dir.startswith("domain/") and (Path(sh).parent / "spec.md").is_file():
            continue  # The current build inventory is the domain spec's first tree.
        entries = sheet_entries(sh)
        rel_sheet = os.path.relpath(sh, ROOT)
        if not entries:
            fails.append(f"{rel_sheet}: no section 5t \"Files\" list: D2 has nothing to check against")
            continue
        for n, p, note in entries:
            cs = crate_split(p)
            crate, rel = cs if cs else ("", p)
            if not crate:
                crate = "sheet:" + sheet_dir + "/"
            rows.append((f"{rel_sheet}:{n}", crate, rel, namespace(crate, sheet_dir), note))
    model = {}  # crate key -> (full dir paths, dir names, parents of a placeholder dir)
    for where, crate, rel, ns, note in rows:
        full, names, holders = model.setdefault(crate, (set(), set(), set()))
        parts = rel.split("/")
        for k in range(1, len(parts)):
            full.add("/".join(parts[:k]))
            names.add(parts[k - 1])
            if parts[k - 1].startswith("<"):
                holders.add("/".join(parts[:k - 1]))
        if note == "EACH-WITH" and rel.endswith(".rs"):
            names.add(os.path.basename(rel)[:-3])
    notes = {(crate, rel): note for _, crate, rel, _, note in rows if note}
    sheet_notes = {(where.split("/sheet.md:")[0], rel): note for where, _, rel, _, note in rows if note}
    seen = set()
    for where, crate, rel, ns, note in rows:
        name = os.path.basename(rel)
        if name in MANIFESTS:
            continue
        full, names, holders = model[crate]
        if not crate.startswith("sheet:"):
            names = set()  # a moves path is exact: its directory must be at the same place
        work_order = where.rsplit("/", 1)[0]
        module_note = note or notes.get((crate, rel)) or sheet_notes.get((work_order, rel))
        why = judge(rel, (full, names, holders), ns, module_note)
        if why and (where, rel) not in seen:
            seen.add((where, rel))
            shown = "src/" + rel if crate.startswith("sheet:") else crate + "src/" + rel
            fails.append(f"{where}: {shown}: {why}")
    for f in fails:
        print(f)
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
