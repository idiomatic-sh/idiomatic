#!/usr/bin/env python3
"""coverage.py [CONTRACTS_DIR]: proves the 24 work orders' moves.tsv files account for the perf tip (bead
ryo-fmx3.1.13.23.4.111). Read-only on the product repository; writes coverage.tsv (path, crate, change) beside the
crate folders and prints one line per failure (nothing when the work orders are complete).

The tip is every file under crates/ryo at 2a207464c (`git ls-tree`), plus any other tip path a row moves (the two
Tastemaker live-image files the benchmarks take). A row claims tip files when its source_rev is the tip; its source_path
is a file or a glob (`**` any depth, `*` within one name, `{a,b}` alternatives). An explicit file row overrides every
glob that also matches the file ("the files listed in their own rows are excepted"); among globs the most specific (the
longest text before its first wildcard) wins.

Failures:
- a tip file no row claims (moved, or left-behind with a reason);
- a tip file claimed twice over the same lines by two crates: a file split across crates is claimed by line ranges that
  do not overlap, so each line has one owner; a whole-file claim admits no other crate's claim (the other crate's row
  cites it with `from .. (moved by ..)` and has no source); within one crate, the same lines may feed two destinations
  (a function split into concepts) but may not be both moved and left behind, nor written twice to one destination;
- a tip file two globs claim equally specifically;
- a left-behind row with no reason (empty note);
- a row with no source (`-`) whose note cites `from REV:PATH[:LINES] (moved by <crate>)` (a file copied or restated from
  lines another crate moves) where the cited source range is absent or the named owner has no corresponding placing move;
- a row whose source path (or glob) matches nothing at its revision, or whose line range runs past the file's end,
  or whose revision does not exist (rows at other revisions, `restored-main` and `from-branch:`, are checked for
  existence and range only: they claim no tip file)."""
import collections, os, re, subprocess, sys

ROOT = sys.argv[1] if len(sys.argv) > 1 else os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
REPO = "/workspaces/idiomatic-public-benchmark"
TIP = "2a207464c"
FOLDERS = ["domain/measure", "domain/table", "domain/tree", "domain/symbols", "domain/relations", "domain/operators", "domain/ryoql",
           "domain/plan", "domain/programs", "application/screen", "application/execute", "application/project",
           "outbound/language", "outbound/store", "outbound/cache", "outbound/corpus", "outbound/scheduler",
           "inbound/lint", "inbound/validate", "inbound/describe", "edges/sdk", "edges/cli", "languages", "benchmarks",
           "outbound/profile"]  # OPT-IN 29 Nov: the published crate of every real tool
NO_SOURCE = {"-", "new", ""}


def git(*args):
    return subprocess.run(["git", "-C", REPO, *args], capture_output=True, text=True, check=False)


TREES, LINES = {}, {}


def tree(rev):
    if rev not in TREES:
        out = git("ls-tree", "-r", "--name-only", rev)
        TREES[rev] = set(out.stdout.splitlines()) if out.returncode == 0 else None
    return TREES[rev]


def line_count(rev, path):
    if (rev, path) not in LINES:
        out = subprocess.run(["git", "-C", REPO, "cat-file", "-p", f"{rev}:{path}"], capture_output=True, check=False)
        LINES[(rev, path)] = out.stdout.count(b"\n") + (1 if out.stdout and not out.stdout.endswith(b"\n") else 0)
    return LINES[(rev, path)]


def braces(pattern):
    m = re.search(r"\{([^{}]*)\}", pattern)
    if not m:
        return [pattern]
    return [x for alt in m.group(1).split(",") for x in braces(pattern[:m.start()] + alt + pattern[m.end():])]


def glob_regex(pattern):
    out, i = "", 0
    while i < len(pattern):
        if pattern.startswith("**", i):
            out, i = out + ".*", i + 2
        elif pattern[i] == "*":
            out, i = out + "[^/]*", i + 1
        elif pattern[i] == "?":
            out, i = out + "[^/]", i + 1
        else:
            out, i = out + re.escape(pattern[i]), i + 1
    return re.compile(out + r"\Z")


def is_glob(path):
    return any(c in path for c in "*?{")


def specificity(pattern):
    return len(re.split(r"[*?{]", pattern, maxsplit=1)[0])


def ranges(text):
    """'1-26' or '21,23,39-40' -> [(1, 26)] / [(21, 21), (23, 23), (39, 40)]; '' -> None (the whole file)."""
    if not text.strip():
        return None
    out = []
    for part in text.split(","):
        a, _, b = part.strip().partition("-")
        out.append((int(a), int(b or a)))
    return out


def fmt(r):
    return "whole file" if r is None else ",".join(f"{a}-{b}" if a != b else str(a) for a, b in r)


def overlap(r1, r2):
    if r1 is None or r2 is None:
        return True
    return any(a1 <= b2 and a2 <= b1 for a1, b1 in r1 for a2, b2 in r2)


fails = []
rows = []  # (crate, file:line, rev, path, lines, change, note)
for crate in FOLDERS:
    p = os.path.join(ROOT, crate, "moves.tsv")
    # a dropped crate (sheet.md starts DROPPED) has no work order: its sheet.md holds its left-behind rows
    dropped = open(os.path.join(ROOT, crate, "sheet.md"), encoding="utf-8").readline().startswith("DROPPED")
    if dropped:
        p = os.path.join(ROOT, crate, "sheet.md")
    for n, raw in enumerate(open(p, encoding="utf-8"), 1):
        line = raw.rstrip("\n")
        if dropped and (line.count("\t") != 5 or line.split("\t")[4] != "left-behind"):
            continue
        if not line.strip() or line.lstrip("# ").startswith(("DRAFT", "DROPPED")) or line.startswith("source_rev\t"):
            continue
        c = line.split("\t")
        if len(c) != 6:
            fails.append(f"{crate}/moves.tsv:{n}: {len(c)} columns, want 6")
            continue
        rows.append((crate, f"{crate}/moves.tsv:{n}", *c))
# GAPS 29 Nov (gap 13): the workspace's own files (crates/ryo/Cargo.toml, Cargo.lock, release-plz.toml, tastemaker.toml,
# tastemaker.lock) are beads .1 and .26's, so their rows sit in BUILD.md (section 3, steps 1.4 and 4.3) in moves.tsv form, not in a crate's.
for n, raw in enumerate(open(os.path.join(ROOT, "BUILD.md"), encoding="utf-8"), 1):
    c = raw.rstrip("\n").strip().split("\t")
    if len(c) == 6 and re.fullmatch(r"[0-9a-f]{9,40}", c[0]):
        rows.append(("workspace", f"BUILD.md:{n}", *c))

tip_files = {f for f in tree(TIP) if f.startswith("crates/ryo/")}
claims = collections.defaultdict(list)  # tip path -> [(explicit, specificity, crate, where, lines, change)]
FROM = re.compile(r"\bfrom ([0-9a-f]{9,40}):([^\s:]+)(?::([^\s]+))? \(moved by ([a-z/]+)\)")
for crate, where, rev, path, lines, dest, change, note in rows:
    if rev in NO_SOURCE or path in NO_SOURCE:
        for frev, fpath, flines, owner in FROM.findall(note):
            files = tree(frev)
            if files is None or fpath not in files:
                fails.append(f"{where}: the cited source {frev}:{fpath} does not exist")
            elif owner not in FOLDERS:
                fails.append(f"{where}: cites {fpath} as moved by {owner}, which is not a crate folder")
            else:
                count = line_count(frev, fpath)
                try:
                    requested = ranges(flines) or [(1, count)]
                    if any(a < 1 or b < a or b > count for a, b in requested):
                        raise ValueError()
                except ValueError:
                    fails.append(f"{where}: invalid source range {flines} for {fpath} ({count} lines)")
                    continue
                covered = set()
                for placing, location, rev2, path2, lines2, dest2, change2, _ in rows:
                    if placing != owner or rev2 != frev or change2 == "left-behind" or dest2 in NO_SOURCE:
                        continue
                    if not any(glob_regex(pattern).fullmatch(fpath) for pattern in braces(path2)):
                        continue
                    for lo, hi in ranges(lines2) or [(1, count)]:
                        covered.update(range(lo, hi + 1))
                if any(n not in covered for lo, hi in requested for n in range(lo, hi + 1)):
                    fails.append(f"{where}: {owner} has no placing move covering {frev}:{fpath}:{flines}")
        continue
    if change == "left-behind" and not note.strip():
        fails.append(f"{where}: left-behind {path} gives no reason")
    files = tree(rev)
    if files is None:
        fails.append(f"{where}: revision {rev} does not exist")
        continue
    try:
        r = ranges(lines)
    except ValueError:
        fails.append(f"{where}: line range {lines!r} is not N-M[,N-M]")
        continue
    if is_glob(path):
        pats = [glob_regex(x) for x in braces(path)]
        matched = sorted(f for f in files if any(p.match(f) for p in pats))
        if not matched:
            fails.append(f"{where}: {path} matches nothing at {rev}")
        if r is not None:
            fails.append(f"{where}: a glob row ({path}) with a line range")
        explicit, spec = False, specificity(path)
    else:
        matched = [path] if path in files else []
        if not matched:
            fails.append(f"{where}: {path} does not exist at {rev}")
        elif r is not None:
            count = line_count(rev, path)
            bad = [f"{a}-{b}" for a, b in r if a < 1 or b < a or b > count]
            if bad:
                fails.append(f"{where}: {path} has {count} lines at {rev}; range {','.join(bad)} runs past it")
        explicit, spec = True, len(path)
    if rev[:9] != TIP[:9]:
        continue
    for f in matched:
        claims[f].append((explicit, spec, crate, where, r, change, dest))
        tip_files.add(f)

out = []
for f in sorted(tip_files):
    cs = claims.get(f, [])
    if not cs:
        fails.append(f"unclaimed: {f}")
        out.append((f, "-", "UNCLAIMED"))
        continue
    explicit = [c for c in cs if c[0]]
    if explicit:
        win = explicit
    else:
        top = max(c[1] for c in cs)
        win = [c for c in cs if c[1] == top]
        if len(win) > 1:
            fails.append(f"two globs claim {f}: " + "; ".join(c[3] for c in win))
    crates = sorted({c[2] for c in win})
    for i, a in enumerate(win):
        for b in win[i + 1:]:
            if not overlap(a[4], b[4]):
                continue
            # one crate may restate the same lines in two of its own files (a function split into concepts);
            # it may not leave behind lines it also moves, nor write the same lines twice to one destination
            if a[2] == b[2] and "left-behind" not in (a[5], b[5]) and a[6] != b[6]:
                continue
            who = "two crates claim" if a[2] != b[2] else "one crate claims twice"
            fails.append(f"{who} the same lines of {f}: {a[3]} ({fmt(a[4])}), {b[3]} ({fmt(b[4])})")
    changes = sorted({c[5] for c in win})
    out.append((f, ",".join(crates), "+".join(changes)))

with open(os.path.join(ROOT, "coverage.tsv"), "w", encoding="utf-8") as fh:
    fh.write("path\tcrate\tchange\n")
    for row in out:
        fh.write("\t".join(row) + "\n")
for f in fails:
    print(f)
summary = collections.Counter(c for _, c, _ in out)
print(f"{len(out)} tip files, {len(fails)} failures; " + ", ".join(f"{k} {v}" for k, v in sorted(summary.items())),
      file=sys.stderr)
sys.exit(1 if fails else 0)
