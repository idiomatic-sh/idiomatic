#!/usr/bin/env python3
"""check-files.py [CONTRACTS_DIR]: review check D2 (REVIEW-CHECKLIST.md; bead ryo-fmx3.1.13.23.4.133). Prints one line per
destination file whose name is not a primitive, and nothing when every file is one (exit 1 on a failure, 0 when clean).

Read: every destination path of every `moves.tsv` (column `destination_path`), and every file of every sheet's section
5t "Files" list (a tree in a fence, or bullets of backticked paths). Owner, 28 Nov: "file names are design primitives";
PATTERN.md sections 1-3: concepts, values and items are directories, files are named only by their primitive.

A file under a crate's `src/` passes when its name is one of:
- the primitives of PATTERN.md section 2: interface.rs service.rs types.rs value.rs constants.rs errors.rs item.rs;
- the companions of PATTERN.md section 2: `<anything>_test.rs`, fixtures.rs, any file under a `fixtures/` directory
  (fixtures/contract.rs, fixtures/fake.rs, the concept spec's fixtures/{group}.rs), and the concept spec's test groups
  (`<x>_test/.../test.rs`, `<x>_test/.../fixtures.rs`);
- the crate root src/lib.rs or src/main.rs;
- a module file `<dir>.rs` with a directory `<dir>/` beside it (in the moves or the sheet's list; a placeholder such as
  `<item>.rs` counts as one), which the sheet does not describe as holding anything but `mod` lines;
- src/cases.rs, the case-table harness (the `domain` 0.1.0 and `concept` 0.2.0 specs);
- outside `domain/` only (nu-hex 0.4.0 and the Ryo `language` spec's readers, checklist D1): use_case.rs factory.rs
  adapter.rs schemas.rs acceptance.rs acceptance.feature composition.rs;
- in `edges/` only (the `cli` 0.12, `command` 0.2, `entry` 0.1 and `sdk` 0.1 specs, checklist D1): command.rs
  composition.rs connections.rs entry.rs macros.rs contract.rs, and the cli spec's fixed files src/edge.rs,
  src/languages.rs, src/outcome.rs, src/outcome/remedy.rs, src/output.rs, src/output/{dry_run,pager,progress}.rs,
  src/resources.rs, src/timings.rs, src/timings/phases.rs.
Out of D2's scope (not printed): manifests and packaging files (Cargo.toml, Cargo.lock, package.json, pyproject.toml,
tastemaker.toml, benchmark.toml, README.md, LICENSE), files outside a crate's `src/` (tests/, benches/, benchmarks/ data,
workspace configuration, docs, Tastemaker assets), whole-directory globs (`dir/**`: they show `dir/` exists, nothing more) and dropped rows (`-`).
A sheet with no section 5t "Files" list is printed once (the reviewer has nothing to check D2 against)."""
import glob, os, re, sys

ROOT = sys.argv[1] if len(sys.argv) > 1 else os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PRIMITIVES = {"interface.rs", "service.rs", "types.rs", "value.rs", "constants.rs", "errors.rs", "item.rs", "fixtures.rs"}
NU_HEX = {"use_case.rs", "factory.rs", "adapter.rs", "schemas.rs", "acceptance.rs", "acceptance.feature",
          "composition.rs"}
EDGE_ROLES = {"command.rs", "composition.rs", "connections.rs", "entry.rs", "macros.rs", "contract.rs"}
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
    if name in PRIMITIVES or name.endswith("_test.rs"):
        return None
    if "fixtures" in parts[:-1]:
        return None
    if any(p.endswith("_test") for p in parts[:-1]) and name in ("test.rs", "fixtures.rs"):
        return None
    if rel == "cases.rs":
        return None
    if ns != "domain" and name in NU_HEX:
        return None
    if ns == "edges" and (name in EDGE_ROLES or rel in CLI_FIXED):
        return None
    if name.endswith(".rs") and (name.startswith("<") or has_dir(rel, dirs)):
        if mod_note is not None and not mod_note_ok(mod_note):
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
    code = re.findall(r"`([^`]*)`", note)
    if code:
        parts = [p.strip() for c in code for p in c.split(";")]
        return all(not p or MOD_LINE.match(p) for p in parts)
    words = re.sub(r"\[[^\]]*\]|\([^()]*\)", "", note).strip()
    return not words or bool(re.search(r"\bmod\b|module file", words))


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
            if not cell or cell == "-":
                continue
            for p in split_dest(cell):
                out.append((n, p))  # a glob (`dir/**`) shows its directory; it is not judged itself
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
    for mv in sorted(glob.glob(os.path.join(ROOT, "**", "moves.tsv"), recursive=True)):
        sheet_dir = os.path.relpath(os.path.dirname(mv), ROOT)
        for n, p in moves_entries(mv):
            cs = crate_split(p)
            if not cs:
                continue
            crate, rel = cs
            rows.append((f"{os.path.relpath(mv, ROOT)}:{n}", crate, rel, namespace(crate, ""), None))
    for sh in sorted(glob.glob(os.path.join(ROOT, "**", "sheet.md"), recursive=True)):
        sheet_dir = os.path.relpath(os.path.dirname(sh), ROOT)
        if sheet_dir.split("/")[0] not in ("domain", "application", "outbound", "inbound", "edges", "languages",
                                            "benchmarks"):
            continue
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
    seen = set()
    for where, crate, rel, ns, note in rows:
        name = os.path.basename(rel)
        if name in MANIFESTS or "*" in rel:
            continue
        full, names, holders = model[crate]
        if not crate.startswith("sheet:"):
            names = set()  # a moves path is exact: its directory must be at the same place
        why = judge(rel, (full, names, holders), ns, None if note == "EACH-WITH" else note)
        if why and (where, rel) not in seen:
            seen.add((where, rel))
            shown = "src/" + rel if crate.startswith("sheet:") else crate + "src/" + rel
            fails.append(f"{where}: {shown}: {why}")
    for f in fails:
        print(f)
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
