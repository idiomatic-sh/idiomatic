#!/usr/bin/env python3
"""crate-map-from-moves.py [OUT]: the per-crate instruction split's map, generated from the work orders (bead ryo-fmx3.1.13.23.4.129).

Reads every moves.tsv under gate-paths.conf MOVES_ROOT (contracts/*/*/moves.tsv, languages/moves.tsv, benchmarks/moves.tsv) and writes
OUT (default gate-paths.conf CRATE_MAP_FROM_MOVES), one row per placed source range, tab separated:

  file  <build-139 path>  <lines or ->  <new library>  <old library>  <moves.tsv:line>
  tree  <new crate folder>  -  <new library>  -  <moves.tsv:line>

`file` rows: a source file at build 139 (gate-paths.conf REFERENCE_REVISION) and the lines a row gives one crate; `-` is every line of
the file no range row of it names. No two rows of one file cover one line. The new library is the crate of the row's destination: the
nearest folder with a Cargo.toml destination row that is the nearest such folder of some destination .rs file; its library from that
row's note (`lib`/`library`/`[lib] name ryo_..`, `package <name>`), else `idiomatic-sh-<name>` as <name> with `-` as `_`, else the
build-139 library of the manifest it moves from. A `left-behind` row's library is `(left behind)`: build-139 code the new tree does not
carry. The old library is the build-139 crate the path sits in (its Cargo.toml at REFERENCE_REVISION, read with git).
- `<folder>/**` covers every build-139 file under the folder no row names by path (destination `<folder2>/**` keeps the rest of the
  path); of two, the longer folder wins. Other patterns (`{a,b}`) are counted, not expanded.
- A row from another revision is used only when its file is byte-identical at REFERENCE_REVISION (git diff, read-only); otherwise its
  lines do not describe build 139 and it is skipped (counted, with the rows whose file build 139 does not have).
- Where rows overlap, a range row beats a whole-file row, and a placed row beats a `left-behind` one (a coverage row says the tip's copy
  is not the source while a row from main, identical at build 139, places the same bytes). Two placed crates on one line are a conflict.
`tree` rows: each new crate's folder, so a trace of the new tree maps by path too.

Prints the counts and every conflict, and exits 1 on a conflict in a .rs file.
Never writes to the product repository: git is read-only (ls-tree, show, diff)."""
from collections import defaultdict
from pathlib import Path
import re, subprocess, sys

sys.path.insert(0, str(Path(__file__).resolve().parents[3]))
import gate_paths

ROOT = gate_paths.path("MOVES_ROOT")
REPO = gate_paths.get("GATE_REPO")
REF = gate_paths.get("REFERENCE_REVISION")
OUT = Path(sys.argv[1]) if len(sys.argv) > 1 else gate_paths.path("CRATE_MAP_FROM_MOVES")
LEFT = "(left behind)"


def git(*args):
    return subprocess.run(["git", "-C", REPO, *args], capture_output=True, text=True, check=True).stdout


def moves_files():
    return sorted(ROOT.glob("*/*/moves.tsv")) + [ROOT / "languages/moves.tsv", ROOT / "benchmarks/moves.tsv"]


def moves_digest():
    """sha256 over every moves.tsv (path and bytes): written in the map's header; price-root-split.py refuses a map whose digest differs."""
    import hashlib
    h = hashlib.sha256()
    for path in moves_files():
        h.update(str(path.relative_to(ROOT)).encode() + b"\0" + path.read_bytes() + b"\0")
    return h.hexdigest()


def rows():
    for path in moves_files():
        for number, line in enumerate(path.read_text().splitlines(), 1):
            cols = line.split("\t")
            if len(cols) < 5 or cols[0] == "source_rev":
                continue
            yield f"{path.relative_to(ROOT)}:{number}", cols


def ranges(text):
    """'1-10,191-298' -> [(1, 10), (191, 298)]; '' or '-' -> None (the whole file)."""
    text = text.strip()
    if not text or text == "-":
        return None
    out = []
    for part in text.split(","):
        lo, _, hi = part.strip().partition("-")
        out.append((int(lo), int(hi or lo)))
    return out


def library_of_note(note):
    """The library a destination Cargo.toml row's note names: `lib ryo_x`, `library ryo_x`, `[lib] name ryo_x`, else `package <name>`
    (`idiomatic-sh-` dropped, `-` as `_`), else None."""
    m = re.search(r"(?:\[lib\] name|\blibrary|\blib)\s+(ryo(?:_[a-z0-9_]*[a-z0-9])?)\b", note)
    if m:
        return m[1]
    m = re.search(r"\bpackage\s+([a-z][a-z0-9-]*[a-z0-9])", note)
    return m[1].removeprefix("idiomatic-sh-").replace("-", "_") if m else None


def main():
    all_rows = list(rows())
    tracked = set(git("ls-tree", "-r", "--name-only", REF).splitlines())
    # the old crates at build 139: folders with a Cargo.toml, their library from [lib] name or the package name
    old_roots = {}
    for manifest in sorted(t for t in tracked if t.endswith("/Cargo.toml")):
        text = git("show", f"{REF}:{manifest}")
        lib = re.search(r"^\[lib\][^\[]*?^name\s*=\s*\"([^\"]+)\"", text, re.M | re.S)
        pkg = re.search(r"^\[package\][^\[]*?^name\s*=\s*\"([^\"]+)\"", text, re.M | re.S)
        if lib or pkg:
            old_roots[manifest.rsplit("/", 1)[0]] = lib[1] if lib else pkg[1].replace("-", "_")

    def old_library(path):
        parts = path.split("/")
        for n in range(len(parts) - 1, 0, -1):
            folder = "/".join(parts[:n])
            if folder in old_roots:
                return old_roots[folder]
        return "-"

    # the new crates: a folder with a Cargo.toml destination row that is the nearest such folder of some destination .rs file (a virtual
    # workspace is the nearest of none). Its library: the row's note; else, for an `idiomatic-sh-<name>` folder, <name> with `-` as `_`;
    # else the build-139 library of the manifest it moves from; else the folder's name.
    manifests = {}
    for origin, cols in all_rows:
        dest = cols[3]
        if dest.endswith("/Cargo.toml") and "/tests/" not in dest and "/fixtures/" not in dest:
            manifests.setdefault(dest[: -len("/Cargo.toml")], []).append((origin, cols))

    def nearest(dest, folders):
        parts = dest.split("/")
        for n in range(len(parts) - 1, 0, -1):
            if "/".join(parts[:n]) in folders:
                return "/".join(parts[:n])
        return None

    used = {nearest(cols[3], manifests) for _, cols in all_rows if cols[3].endswith(".rs")} - {None}
    roots = {}
    for folder in sorted(used):
        notes = [library_of_note(cols[5]) for _, cols in manifests[folder]]
        name = folder.rsplit("/", 1)[-1]
        olds = [old_roots.get(cols[1].rsplit("/", 1)[0]) for _, cols in manifests[folder] if cols[1].endswith("/Cargo.toml")]
        lib = next((n for n in notes if n), None) or (name.removeprefix("idiomatic-sh-").replace("-", "_") if name.startswith("idiomatic-sh-")
                                                      else next((o for o in olds if o), None) or name.replace("-", "_"))
        roots[folder] = (lib, None, manifests[folder][0][0])

    def new_library(dest):
        folder = nearest(dest, roots)
        return roots[folder][0] if folder else None

    # rows to files: `<folder>/**` covers every build-139 file under the folder that no row names by path (its destination `<folder2>/**`
    # keeps the rest of the path); of two such rows the longer folder wins. Other patterns (`{a,b}`) are counted, not expanded.
    named = {cols[1] for _, cols in all_rows if "*" not in cols[1] and "{" not in cols[1]}
    expanded, patterns = [], 0
    for origin, cols in all_rows:
        rev, src, lines, dest, change = cols[:5]
        if rev in ("-", "new", "") or src in ("-", ""):
            continue
        if src.endswith("/**") and "*" not in src[:-3] and "{" not in src:
            folder = src[:-3]
            for f in sorted(t for t in tracked if t.startswith(folder + "/") and t not in named):
                to = dest[:-3] + f[len(folder):] if dest.endswith("/**") else dest
                expanded.append((len(folder), origin, rev, f, lines, to, change))
        elif "*" in src or "{" in src:
            patterns += 1
        else:
            expanded.append((1 << 30, origin, rev, src, lines, dest, change))
    deepest = defaultdict(int)
    for depth, _, _, f, *_ in expanded:
        deepest[f] = max(deepest[f], depth)
    expanded = [e for e in expanded if e[0] == deepest[e[3]]]

    # a row from another revision describes build 139 only if the file is the same there
    same = {}
    by_rev = defaultdict(set)
    for _, _, rev, f, *_ in expanded:
        if not REF.startswith(rev) and f in tracked:
            by_rev[rev].add(f)
    for rev, paths in by_rev.items():
        paths = sorted(paths)
        differ = set()
        for i in range(0, len(paths), 500):
            differ |= set(git("diff", "--name-only", rev, REF, "--", *paths[i:i + 500]).splitlines())
        for f in paths:
            same[(rev, f)] = f not in differ

    skipped, absent, unplaced = defaultdict(int), defaultdict(int), []
    lines_of = defaultdict(list)  # path -> [(ranges or None, library, origin)]
    for _, origin, rev, src, lines, dest, change in expanded:
        if src not in tracked:
            absent[rev] += 1
            continue
        if not REF.startswith(rev) and not same[(rev, src)]:
            skipped[rev] += 1
            continue
        if change == "left-behind" or dest in ("-", ""):
            lib = LEFT
        else:
            lib = new_library(dest)
            if lib is None:
                unplaced.append((origin, src, dest))
                if src.endswith(".rs"):
                    print(f"NO CRATE {origin}: {src} -> {dest}")
                lib = "(no crate)"
        lines_of[src].append((ranges(lines), lib, origin))

    def resolve(claims):
        """One library from the rows that claim a line at one specificity: a placed row wins over `left-behind` (the same bytes are carried
        by the placed row: a coverage row says the tip's copy is not the source while a row from main, identical at build 139, places it);
        two placed libraries are a conflict (None)."""
        libs = {lib for lib, _ in claims}
        if len(libs) > 1:
            libs.discard(LEFT)
        return (next(iter(libs)), tuple(sorted({o for l, o in claims if l in libs}))) if len(libs) == 1 else None

    # one row per line range, resolved so no two rows of a file cover one line: a range row is more specific than a whole-file row (`-`),
    # which then covers only the lines no range names
    out, conflicts = [], []
    for src in sorted(lines_of):
        entries = lines_of[src]
        whole = [(lib, o) for r, lib, o in entries if r is None]
        claimed = defaultdict(list)
        for r, lib, o in entries:
            for lo, hi in r or ():
                for n in range(lo, hi + 1):
                    claimed[n].append((lib, o))
        if whole:
            won = resolve(whole)
            if won is None:
                conflicts.append((src, "whole file", sorted(f"{l} ({o})" for l, o in whole)))
            else:
                out.append(("file", src, "-", won[0], old_library(src), ",".join(won[1])))
        run = None
        for n in sorted(claimed) + [None]:
            won = resolve(claimed[n]) if n is not None else None
            if n is not None and won is None:
                conflicts.append((src, n, sorted(f"{l} ({o})" for l, o in claimed[n])))
            if run and (n is None or won is None or n != run[1] + 1 or won != run[2]):
                out.append(("file", src, f"{run[0]}-{run[1]}" if run[1] != run[0] else str(run[0]), run[2][0], old_library(src), ",".join(run[2][1])))
                run = None
            if won is not None:
                run = [run[0], n, won] if run else [n, n, won]
    for folder, (lib, _, origin) in sorted(roots.items()):
        out.append(("tree", folder, "-", lib, "-", origin))

    header = ["# generated by build/ports/stage2/contracts/checks/crate-map-from-moves.py from the work orders (moves.tsv); do not edit.",
              f"# moves-sha256 {moves_digest()}",
              f"# file: a build-139 ({REF[:9]}) source path, its lines (- every line no range row of the file names), the new library, the old "
              "library, the moves.tsv rows. tree: a new crate's folder and its library. No two rows of one file cover one line.",
              "kind\tpath\tlines\tnew_library\told_library\torigin"]
    OUT.write_text("\n".join(header + ["\t".join(r) for r in out]) + "\n")
    rs_conflicts = [c for c in conflicts if c[0].endswith(".rs")]
    print(f"crate-map-from-moves: {len(moves_files())} moves.tsv, {len(lines_of)} build-139 files in {sum(1 for r in out if r[0] == 'file')} "
          f"rows, {len(roots)} new crates; rows of another revision whose file differs at build 139 (skipped): {dict(skipped) or 0}; "
          f"rows whose file is not at build 139: {dict(absent) or 0}; patterns not expanded: {patterns}; destination in no crate: {len(unplaced)}; conflicts: {len(conflicts)} ({len(rs_conflicts)} in .rs) -> {OUT}")
    for src, where, libs in conflicts[:40]:
        print(f"CONFLICT {src}:{where} -> {'; '.join(libs)}")
    sys.exit(1 if rs_conflicts else 0)

if __name__ == "__main__":
    main()
