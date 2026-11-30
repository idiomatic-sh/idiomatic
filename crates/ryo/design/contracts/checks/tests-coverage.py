#!/usr/bin/env python3
"""tests-coverage.py [CONTRACTS_DIR]: proves behaviour is carried, not only signatures (bead ryo-fmx3.1.13.23.4.130).
Read-only on the product repository; writes tests-coverage.tsv (rev, path, kind, test, rows, sheet, fate) beside the
crate folders and prints one line per failure (nothing when every test and every promise is accounted for).

The tests are, at the perf tip 2a207464c under crates/ryo (`git grep`/`git show`, never a checkout):
- every `#[test]` function (path and name; a name repeated in one file counts each time), and every test binary that
  runs without the harness (a `tests/*.rs` with its own `fn main`, named `main`);
- every case table: a `const NAME: &[Case<..>]` table in a Rust file (its rows counted; the table is carried with the
  runners of its file) and every `cases.toml` row file (its `[[cases]]` rows counted);
- every BDD scenario (`Scenario:` and `Scenario Outline:` lines of an `.feature` file);
and every such test of a file the work orders (`moves.tsv`) restore from main f4ae3bd802 or build 133 f0219b3b3 (any
change but left-behind). The parsed corpora under tests/fixtures are inputs, not tests. A file at main or build 133 that
the rows name in part is restored in part: the tests no row names stay at their revision ("not restored" in the tsv).

They are compared with the union of every tests.tsv (the 21 crate folders, languages/ and benchmarks/). A row names a
test by revision, source path and test name; the name may carry a `Scenario:` / `Scenario Outline:` prefix or an
`item: ` prefix (the relation item tests), a module path (`a::b::succeeds`), several names (`x,y`, `x; y`, `m::{x, y}`)
or a trailing note in parentheses; a case-table row's name or its subject function's name stands for its file's runner.
A row whose test name ends in `*` accounts for every test of its file, and a row whose path is a glob (`**` any depth,
`*` within one name, `{a,b}` alternatives) for every test of every file it matches (the row files); an explicit row
overrides either.

Failures:
- a test no row accounts for, or two explicit rows account for (each test appears exactly once), or two globs claim;
- a row whose fate is not carried, restated, new or dropped; a row with an empty what_it_proves;
- a `dropped` row that does not quote the owner (a `"..."` or a curly-quoted span in what_it_proves): the owner's rule
  is never to drop a test or contract on dead-code evidence, so a drop needs the owner's words;
- a row at a revision that names a test that revision does not have (a stale or misspelt name);
- a promise of a crate that no tests.tsv row of that crate proves: a row proves promise N when its what_it_proves cites
  it as `[promise N]` (or `[promises N, M]`). The promises are the rows `REQ-<CRATE>-N` of spec.md "## 6. Requirements"
  (templates/spec.md; <CRATE> the folder's last name in capitals, else a failure); a crate with no spec.md yet (the
  rewrite to the templates, bead ryo-fmx3.1.13.23.4.171.2) is read from its summary.md: each numbered item of "The
  contract: what it promises", or of benchmarks' "The contract: what each benchmark measures"; a summary whose first
  line is `DROPPED .. (owner: "..")` promises nothing."""
import collections, os, re, subprocess, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from spec_sections import section, table_rows

ROOT = sys.argv[1] if len(sys.argv) > 1 else os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
REPO = "/workspaces/idiomatic-public-benchmark"
TIP, MAIN, B133 = "2a207464c", "f4ae3bd802", "f0219b3b3"
FOLDERS = ["domain/table", "domain/tree", "domain/symbols", "domain/relations", "domain/operators", "domain/ryoql",
           "domain/plan", "domain/programs", "application/screen", "application/execute", "application/project",
           "outbound/language", "outbound/store", "outbound/cache", "outbound/corpus", "outbound/scheduler",
           "inbound/lint", "inbound/validate", "inbound/describe", "edges/sdk", "edges/cli", "languages", "benchmarks"]
FATES = {"carried", "restated", "new", "dropped"}
NO_SOURCE = {"-", "new", ""}
QUOTE = re.compile(r'"[^"]{3,}"|“[^”]{3,}”')


def git(*args):
    return subprocess.run(["git", "-C", REPO, *args], capture_output=True, text=True, check=False)


TREES, BLOBS = {}, {}


def tree(rev):
    if rev not in TREES:
        out = git("ls-tree", "-r", "--name-only", rev)
        TREES[rev] = set(out.stdout.splitlines()) if out.returncode == 0 else set()
    return TREES[rev]


def blob(rev, path):
    if (rev, path) not in BLOBS:
        out = git("show", f"{rev}:{path}")
        BLOBS[(rev, path)] = out.stdout if out.returncode == 0 else ""
    return BLOBS[(rev, path)]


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
        else:
            out, i = out + re.escape(pattern[i]), i + 1
    return re.compile(out + r"\Z")


def is_glob(path):
    return any(c in path for c in "*?{")


def expand(rev, pattern):
    if not is_glob(pattern):
        return [pattern] if pattern in tree(rev) else []
    regs = [glob_regex(p) for p in braces(pattern)]
    return sorted(f for f in tree(rev) if any(r.match(f) for r in regs))


TEST_FN = re.compile(r"#\[test\]\s*(?:#\[[^\]]*\]\s*)*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+([A-Za-z_][A-Za-z0-9_]*)")
TABLE = re.compile(r"const\s+([A-Z][A-Z0-9_]*)\s*:\s*&\[\s*Case\s*<[^=]*=\s*&\[")
SCENARIO = re.compile(r"^\s*(Scenario(?: Outline)?):\s*(.+?)\s*$", re.M)


def top_level_items(text, start):
    """The number of top-level elements of the array literal whose `[` is at text[start - 1]."""
    depth, items, seen, i, n = 1, 0, False, start, len(text)
    while i < n and depth:
        c = text[i]
        if c == '"' or (c == "r" and text[i + 1:i + 2] in ('"', "#") and not text[i - 1].isalnum()):
            if c == "r":
                j = i + 1
                hashes = 0
                while text[j] == "#":
                    hashes, j = hashes + 1, j + 1
                end = text.find('"' + "#" * hashes, j + 1)
                i = end + 1 + hashes
            else:
                j = i + 1
                while j < n and text[j] != '"':
                    j += 2 if text[j] == "\\" else 1
                i = j + 1
            seen = True
            continue
        if c == "'" and re.match(r"'(\\.|[^\\'])'", text[i:i + 4]):
            i += len(re.match(r"'(\\.|[^\\'])'", text[i:i + 4]).group(0))
            seen = True
            continue
        if c == "/" and text[i + 1:i + 2] == "/":
            i = text.find("\n", i)
            continue
        if c in "([{":
            depth += 1
        elif c in ")]}":
            depth -= 1
            if depth == 0:
                break
        elif c == "," and depth == 1:
            items += 1 if seen else 0
            seen = False
            i += 1
            continue
        if not c.isspace() and depth >= 1:
            seen = True
        i += 1
    return items + (1 if seen else 0)


CASE_NAME = re.compile(r'CaseName\(\s*"((?:[^"\\]|\\.)*)"\s*\)')
FN = re.compile(r"\bfn\s+([A-Za-z_][A-Za-z0-9_]*)")


class Inventory:
    """The tests of one file at one revision."""

    def __init__(self, rev, path):
        text = blob(rev, path)
        self.runners, self.cases, self.fns = collections.Counter(), collections.Counter(), set()
        self.tables, self.scenarios, self.rows = [], collections.Counter(), 0
        if path.endswith(".rs"):
            self.runners.update(m.group(1) for m in TEST_FN.finditer(text))
            if re.search(r"/tests/[^/]+\.rs$", path) and re.search(r"^fn main\(", text, re.M):
                self.runners["main"] += 1  # a test binary of its own (harness = false): its main is the test
            self.tables = [(m.group(1), top_level_items(text, m.end())) for m in TABLE.finditer(text)]
            if self.tables:
                self.cases.update(m.group(1) for m in CASE_NAME.finditer(text))
            self.fns = {m.group(1) for m in FN.finditer(text)}
        elif path.endswith(".feature"):
            self.scenarios.update(m.group(2) for m in SCENARIO.finditer(text))
        elif path.endswith("cases.toml"):
            self.rows = len(re.findall(r"^\s*\[\[cases\]\]\s*$", text, re.M))

    def empty(self):
        return not (self.runners or self.scenarios or self.rows)

    def kind(self, name):
        bare = re.sub(r"\s*\(outline\)$", "", name)
        for candidate in (bare, bare.split(": ", 1)[-1], bare.split("::")[-1]):
            if candidate in self.runners:
                return "test", candidate
            if candidate in self.scenarios:
                return "scenario", candidate
            if candidate in self.cases:
                return "case", candidate
            if candidate in self.fns:
                return "fn", candidate
        if set(self.runners) == {"main"}:
            return "test", "main"  # a row naming a part of a test binary names the binary
        return None, name


def is_test_file(path):
    """A Rust file or feature the product compiles or runs, or a row file; the parsed corpora under tests/fixtures are
    inputs, not tests (their `#[test]` lines are text a language reads)."""
    if path.endswith("cases.toml"):
        return True
    return path.endswith((".rs", ".feature")) and "/tests/fixtures/" not in path


INVENTORIES = {}


def inventory(rev, path):
    if (rev, path) not in INVENTORIES:
        INVENTORIES[(rev, path)] = Inventory(rev, path)
    return INVENTORIES[(rev, path)]


def split(name):
    """The tests one row names: `a::b::succeeds,refuses`, `a::b::{succeeds, refuses}` and `x; y` name several tests of
    one file; a trailing parenthetical (`succeeds (20 rows)`) is a note, not part of the name."""
    name = re.sub(r"\s+\([^()]*\)$", "", name.strip())
    braced = re.fullmatch(r"([A-Za-z0-9_:]*)\{([^{}]*)\}", name)
    if braced:
        return [braced.group(1) + p.strip() for p in braced.group(2).split(",")]
    for sep in (";", ","):
        parts = [p.strip() for p in name.split(sep)]
        if len(parts) > 1 and all(re.fullmatch(r"[A-Za-z0-9_:]+", p) for p in parts):
            return parts
    return [name]


def norm(name):
    return re.sub(r"^Scenario(?: Outline)?:\s*", "", name.strip())


fails = []
# ---- the sheets' rows
rows = []  # (crate, where, rev, path, name, dest, fate, proves)
for crate in FOLDERS:
    sheet = os.path.join(ROOT, crate, "tests.tsv")
    if not os.path.exists(sheet):
        fails.append(f"{crate}: no tests.tsv")
        continue
    with open(sheet, encoding="utf-8") as fh:
        for number, line in enumerate(fh, 1):
            cells = line.rstrip("\n").split("\t")
            if len(cells) < 6 or cells[0] == "source_rev":
                continue
            rev, path, name, dest, fate, proves = cells[:6]
            where = f"{crate}/tests.tsv:{number}"
            rows.append((crate, where, rev, path, name, dest, fate, proves))
            if fate not in FATES:
                fails.append(f"{where}: fate `{fate}` is not carried, restated, new or dropped")
            if not proves.strip():
                fails.append(f"{where}: no what_it_proves")
            if fate == "dropped" and not QUOTE.search(proves):
                fails.append(f"{where}: dropped without the owner's words (never drop a test on dead-code evidence)")

# ---- the files whose tests are accounted for
files = []  # (rev, path)
for f in sorted(tree(TIP)):
    if f.startswith("crates/ryo/") and is_test_file(f) and not inventory(TIP, f).empty():
        files.append((TIP, f))
for crate in FOLDERS:
    sheet = os.path.join(ROOT, crate, "moves.tsv")
    if not os.path.exists(sheet):
        continue
    with open(sheet, encoding="utf-8") as fh:
        for line in fh:
            cells = line.rstrip("\n").split("\t")
            if len(cells) < 5 or cells[0] not in (MAIN, B133) or cells[4] == "left-behind":
                continue
            for f in expand(cells[0], cells[1]):
                if is_test_file(f) and not inventory(cells[0], f).empty():
                    if (cells[0], f) not in files:
                        files.append((cells[0], f))

# ---- the rows by file
explicit = collections.defaultdict(list)  # (rev, path) -> [(row, kind, name)]
for row in rows:
    crate, where, rev, path, name, dest, fate, proves = row
    if rev in NO_SOURCE:
        continue
    if is_glob(path):
        matched = expand(rev, path)
        if not matched:
            fails.append(f"{where}: {rev}:{path} matches nothing")
        for f in matched:
            explicit[(rev, f)].append((row, "all", "*"))
        continue
    inv = inventory(rev, path)
    for one in split(name):
        kind, base = ("all", "*") if norm(one).endswith("*") else inv.kind(norm(one))
        if kind == "all" and inv.empty():
            continue
        if kind is None and not inv.empty():
            fails.append(f"{where}: {rev}:{path} has no test `{norm(one)}`")
        explicit[(rev, path)].append((row, kind, base))

out = []  # (rev, path, kind, test, rows, sheet, fate)


def record(rev, path, kind, test, count, hits):
    if hits and hits[0] is None:
        out.append((rev, path, kind, test, count, "-", "not restored"))
        return
    out.append((rev, path, kind, test, count, ",".join(h[1] for h in hits) or "-",
                ",".join(sorted({h[6] for h in hits})) or "MISSING"))


def once(rev, path, kind, test, times, hits, count=1):
    """Fails unless `hits` holds exactly `times` rows; records the test."""
    if len(hits) != times:
        said = "is in no tests.tsv" if not hits else f"is accounted {len(hits)} times for {times}: " + ", ".join(
            h[1] for h in hits)
        fails.append(f"{rev}:{path}: {kind} `{test}`{f' ({count} rows)' if count > 1 else ''} {said}")
    record(rev, path, kind, test, count, hits)


for rev, path in files:
    inv = inventory(rev, path)
    named = explicit.get((rev, path), [])
    if rev != TIP and named:
        # a file restored in part: the rows name the tests the sheets restore; the rest stay at their revision
        for test in list(inv.runners) + list(inv.scenarios):
            if not any(b == test for r, k, b in named) and not any(k in ("case", "fn", "all") for r, k, b in named):
                named.append((None, "unrestored", test))
    whole = [r for r, k, b in named if k == "all"]
    if whole:
        named = [x for x in named if x[1] != "all"]
        for test in list(inv.runners) + list(inv.scenarios) + (["[[cases]]"] if inv.rows else []):
            if not any(b == test for r, k, b in named):
                named.append((whole[0], "scenario" if test in inv.scenarios else "rows" if inv.rows else "test", test))
        if len(whole) > 1:
            fails.append(f"{rev}:{path}: every test claimed {len(whole)} times: " + ", ".join(r[1] for r in whole))
    if inv.rows:
        hits = [r for r, k, b in named]
        once(rev, path, "rows", "[[cases]]", 1, hits, inv.rows)
        continue
    for test, times in inv.scenarios.items():
        if any(k == "unrestored" and b == test for r, k, b in named):
            record(rev, path, "scenario", test, 1, [None])
            continue
        once(rev, path, "scenario", test, times, [r for r, k, b in named if k == "scenario" and b == test])
    by_case = [(r, k, b) for r, k, b in named if k in ("case", "fn")]
    for test, times in inv.runners.items():
        if any(k == "unrestored" and b == test for r, k, b in named):
            record(rev, path, "test", test, 1, [None])
            continue
        hits = [r for r, k, b in named if k == "test" and b == test]
        if by_case and not hits:
            record(rev, path, "test", test, 1, [r for r, k, b in by_case][:1])
            continue
        once(rev, path, "test", test, times, hits)
    if by_case:
        missing = [c for c in inv.cases if not any(b == c for r, k, b in by_case)]
        if rev == TIP and len(by_case) < sum(inv.cases.values()):
            for c in missing:
                once(rev, path, "case", c, 1, [])
        for c, times in inv.cases.items():
            hits = [r for r, k, b in by_case if b == c]
            if len(hits) > times:
                once(rev, path, "case", c, times, hits)
    for table, count in inv.tables:
        record(rev, path, "table", table, count, [r for r, k, b in named if r is not None][:1])

# ---- promises
CITE = re.compile(r"\[promises? (\d+(?:,\s*\d+)*)\]")
PROMISE_HEAD = re.compile(r"^#+\s*The contract: what\b.*$", re.M)
REQ_ID = re.compile(r"REQ-([A-Z0-9-]+)-(\d+)")


def spec_promises(crate, text):
    """[(n, text)] from spec.md section 6's table; a malformed or misnamed ID is a failure."""
    want, out = crate.split("/")[-1].upper(), []
    for cells in table_rows(section(text, "## 6.")):
        m = REQ_ID.fullmatch(cells[0])
        if not m:
            fails.append(f"{crate}/spec.md section 6: ID `{cells[0][:40]}` is not REQ-{want}-N")
            continue
        if m.group(1) != want:
            fails.append(f"{crate}/spec.md section 6: {cells[0]} names {m.group(1)}, want REQ-{want}-N")
        if any(int(m.group(2)) == n for n, _ in out):
            fails.append(f"{crate}/spec.md section 6: {cells[0]} appears twice")
        out.append((int(m.group(2)), cells[1] if len(cells) > 1 else ""))
    return out


def summary_promises(crate, text):
    """[(n, text)] from summary.md's `The contract: what ...` list, or None when it has no such section."""
    m = PROMISE_HEAD.search(text)
    if not m:
        return None
    nxt = re.search(r"^#{1,%d}\s" % len(re.match(r"#+", text[m.start():]).group(0)), text[m.end():], re.M)
    body = text[m.end(): m.end() + nxt.start()] if nxt else text[m.end():]
    return [(int(pm.group(1)), pm.group(2)) for pm in re.finditer(r"^(\d+)\.\s+(.*)$", body, re.M)]


for crate in FOLDERS:
    spec, summary = os.path.join(ROOT, crate, "spec.md"), os.path.join(ROOT, crate, "summary.md")
    if os.path.exists(spec):
        page, promises = "spec.md", spec_promises(crate, open(spec, encoding="utf-8").read())
    elif os.path.exists(summary):
        page, text = "summary.md", open(summary, encoding="utf-8").read()
        if re.match(r"DROPPED .*owner: \"", text):
            continue  # the owner dropped the crate: it promises nothing
        promises = summary_promises(crate, text)
        if promises is None:
            fails.append(f"{crate}/summary.md: no `The contract: what ...` section")
            continue
    else:
        continue
    cited = set()
    for r in rows:
        if r[0] == crate:
            for cm in CITE.finditer(r[7]):
                cited.update(int(n) for n in re.findall(r"\d+", cm.group(1)))
    for number, said in promises:
        if number not in cited:
            fails.append(f"{crate}/{page}: promise {number} ({said[:60]}) has no tests.tsv row that proves it")

with open(os.path.join(ROOT, "tests-coverage.tsv"), "w", encoding="utf-8") as fh:
    fh.write("rev\tpath\tkind\ttest\trows\tsheet\tfate\n")
    for line in out:
        fh.write("\t".join(str(x) for x in line) + "\n")

for line in fails:
    print(line)
