#!/usr/bin/env python3
"""leaks.py [CONTRACTS_DIR] [--plant] [--vocab]: checklist section L (owner, 29 Nov: "we also need to prove that language
concepts and benchmark rules have no leaked into any of the ryo crates"). Prints one line per leak; nothing when clean.

Scanned in active product folders (L2 and L4 in language packages):
  (a) its listing and pages: every item line of api.txt up to `# NO LONGER PUBLIC` (the tag after two spaces is the
      record, not the item); every fenced code block of sheet.md and spec.md (prose, tables and `//` comments explain;
      a line quoting a language's or a benchmark's code, `@rev:languages/..`, shows another crate); every line of
      brief.md, read only for the one-language relations and kinds (a brief names the corpora it measures, `Python
      start-up`, the benchmark rules whose cost a gate holds, `RUF100`, the interpreter its checks run with, the lint gate);
  (b) every source file, or line range, its moves.tsv carries into the new tree (change not left-behind or dropped, a
      destination outside `languages/`, `tools/` and `benchmarks/`), read at its source revision from
      the checkout containing CONTRACTS_DIR (git, read-only), `{a,b}` and `**` expanded.
Vocabularies, all read at the tip 2a207464c:
  L1 language names, case-aware `Go`, and their short forms as word parts of an identifier (`py_kind`, `TsNode`); one
     language's ecosystem words and manifests (`npm`, `PEP`, `uv`, `go.mod`, `package.json`, `f-string`); every
     kind and field the nine languages declare (their `Node`, `Token`, `Extra`, `Field` and Go's `Role` enums, kebab
     case as a kind is written), kept when exactly one language declares it and it is two words or more, matched in a
     string literal (a kind is a word a query or a test writes; as an identifier, `NameRef` or `TypeName`, the same
     spelling is Ryo's own type); the relations only one language can fill (every other language's `walk/fillers.rs`
     answers that the construct is not in it, `NoSuchConstruct` or another `Not*`, never `NotYetRead`); in non-test code,
     an extension, a glob or a file name of one language's sources (a crate manifest names Ryo's own files).
  L2 every rule directory of the Ruff, Oxlint and Clippy packs (`languages/*/benchmarks/linters/*/rules/*`): Ruff codes
     (exactly the pack's: `E0603` is rustc's, `B133` a build), Clippy ids, Oxlint `plugin.rule` ids and their rule part; the linter and
     plugin names.
  L3 a whole string literal, in non-test code outside the catalog crate (domain/relations declares the catalog), that is
     a relation name or a kind any language declares: the engine reads them from the catalog and the contract.
  L4 a path or name of a benchmark pack, case or reference (`benchmarks/`, `linters/`, `cases.toml`, `benchmark.toml`,
     the benchmark crates).
Every exception is a row of ALLOW below, with its reason; there is no other exclusion.
A moved line the builder rewrites (LEAK 29 Nov): a moves.tsv row's note may say how the builder writes a line it carries,
`L<n> «old» -> «new»` (or `L<a>-<b>` for every line of the range holding `old`), or that a line is not carried, `L<n> drop`
(`L<a>-<b> drop`). The scan reads each such line as the builder writes it (`old` replaced, a dropped line skipped), so the
replacement text is itself scanned; a rewrite whose `old` is on none of its lines is reported (STALE), so a note cannot
drift from the code it rewrites.
--plant plants three leaks into the real inputs, in memory (a rule code in domain/operators' api.txt, a language name in
a file application/execute carries, a language-only relation literal in a domain/plan service) and exits 1 unless the
scan reports each. --vocab prints the vocabulary sizes."""
import fnmatch, os, re, subprocess, sys
from collections import defaultdict

ARGS = [a for a in sys.argv[1:] if not a.startswith("--")]
ROOT = ARGS[0] if ARGS else os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
REPO = os.path.abspath(ROOT)
TIP = "2a207464c"
LANGS = ["css", "go", "html", "json", "markdown", "python", "rust", "toml", "typescript"]
NAMED = "python|typescript|javascript|rust|html|css|markdown|json|toml|go|golang"

# ---------------------------------------------------------------- the allowlist
# (checks, term regex, crate regex, place regex, line regex, reason): a finding is allowed when every regex matches
# (`re.search`); place is `api.txt`, `sheet.md`, `spec.md`, `brief.md` or the moved file's destination path.
ALLOW = [
    ("L2 L4", r".", r"^languages$", r"^crates/ryo/crates/languages/[^/]+/benchmarks/linters/", r".",
     "L4 permits the language-owned linter packs to contain their rule ids, cases and references"),
    ("L1 L2 L3 L4", r".", r"^edges/cli$", r"^crates/ryo/([^/]+|\.cargo/.*|\.config/.*)$", r".",
     "a workspace file the command-line sheet carries (Cargo.toml, Cargo.lock, deny.toml, release-plz.toml, tastemaker.toml, "
     "README.md, clippy.toml): it lists every member of the workspace, the languages and the benchmarks among them; no crate's code"),
    ("L1 L2 L3 L4", r".", r".", r"^crates/ryo/tastemaker/", r".",
     "a Tastemaker rule, spec or template over Ryo's own sources, which are Rust: a host's query asset, not engine code"),
    ("L1 L2 L3 L4", r".", r".", r"^crates/ryo/docs/", r".",
     "the product's documentation (the language contract's guide, RyoQL's reference): prose that names the languages as worked cases"),
    ("L1", r"^rust$", r".", r"\.stderr$", r"\$RUST/",
     "a compile-fail fixture's expected compiler output: `$RUST` is the toolchain's own source path"),
    ("L1 L2", rf"^(rust|html|clippy|{'|'.join(['blanket_clippy_restriction_lints'])})$", r".", r"/Cargo\.toml$", r".",
     "a crate manifest's `[lints]` table and its comments: rustc, rustdoc and Clippy lints on Ryo's own code"),
    ("L1", r"^rust$", r".", r".", r"Rust's (own|panic|101)|^```rust|a Rust (string )?literal|the Rust an `expected\.rs`",
     "Rust as the language Ryo itself is written in: its panic text and exit code, a README example of the Rust SDK, "
     "the fixtures' own Rust (`expected.rs`)"),
    ("L1", rf"^({NAMED}|py|ts|js|tsx|rs|pyi|pyproject|npm|pnpm|yarn|uv|pypi|pep|poetry)$|\.(json|mod|toml|lockb?)$|source file\)$|kind\)$",
     r"^edges/(cli|sdk)$",
     r"/Cargo\.toml$|/src/languages\.rs$|/build\.rs$|/tests/|_test\.rs$|/frozen/|/fixtures/", r".",
     "an edge links the languages (check-graph: edges may import languages; Tastemaker's one exception is "
     "`cli/src/languages.rs`): its declared dependencies, the generated list, and the end-to-end tests that run linked languages"),
    ("L1", r"extension or glob\)$", r".", r"sheet\.md$", r"include = \[",
     "a sheet's Tastemaker placement whose `include` globs Ryo's own Rust sources"),
]

# ---------------------------------------------------------------- git, read-only, one batch process
class Git:
    def __init__(self):
        self.p = subprocess.Popen(["git", "-C", REPO, "cat-file", "--batch"], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        self.cache = {}
    def show(self, rev, path):
        key = (rev, path)
        if key not in self.cache:
            self.p.stdin.write(f"{rev}:{path}\n".encode()); self.p.stdin.flush()
            head = self.p.stdout.readline().decode().split()
            if len(head) < 3 or head[-1] == "missing":
                self.cache[key] = None
            else:
                data = self.p.stdout.read(int(head[2])); self.p.stdout.read(1)
                self.cache[key] = data.decode("utf-8", "replace") if head[1] == "blob" else None
        return self.cache[key]
    def ls(self, rev, path):
        out = subprocess.run(["git", "-C", REPO, "ls-tree", "--full-tree", "-r", "--name-only", rev, "--", path], stdout=subprocess.PIPE, text=True, check=True)
        return out.stdout.splitlines()
GIT = Git()

# ---------------------------------------------------------------- words
WORD = re.compile(r"[A-Za-z0-9]+")
def segments(token):
    """A token's words, as the Tastemaker `words` operator reads them: runs of letters and digits, split where a lower case
    letter meets an upper case one, lower case: `PythonProvider` is `python provider`, `ASTs` is `asts`."""
    out = []
    for run in WORD.findall(token):
        out += [p.lower() for p in re.split(r"(?<=[a-z])(?=[A-Z])", run) if p]
    return out
def kebab(name):
    return "-".join(segments(name))

# ---------------------------------------------------------------- vocabularies
NAMES = {"python", "typescript", "javascript", "rust", "html", "css", "markdown", "json", "toml", "golang", "cpython",
         "ecmascript", "pyproject"}
# one language's ecosystem, written as a word: its package managers, manifests and proposals (`npm`, `PEP 508`, `go.mod`)
ECOSYSTEM = {"npm", "pnpm", "yarn", "pypi", "pep", "pip", "poetry", "uv", "tsconfig", "fstring"}
MANIFESTS = re.compile(r"(^|[^\w.])(package\.json|go\.mod|go\.sum|pyproject\.toml|setup\.py|tsconfig\.json|uv\.lock|"
                       r"package-lock\.json|pnpm-lock\.yaml|bun\.lockb?|f-strings?)\b", re.I)
SHORT = {"py", "pyi", "ts", "tsx", "js", "jsx", "mjs", "cjs", "rs"}  # word parts of an identifier: `py_kind`, `TsNode`
SOURCE_EXT = {"py", "pyi", "ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs", "go", "css", "html", "htm", "rs"}
LINTERS = {"ruff", "oxlint", "clippy", "eslint", "pylint", "flake8", "pyflakes", "pycodestyle", "biome"}

def enum_variants(text, names):
    found = defaultdict(list)
    for m in re.finditer(r"enum (" + "|".join(names) + r")\s*\{", text):
        depth, i = 1, m.end()
        while i < len(text) and depth:
            depth += {"{": 1, "}": -1}.get(text[i], 0); i += 1
        body = re.sub(r"(?m)^\s*(///|//|#\[).*$", "", text[m.end():i - 1])
        found[m.group(1)] += re.findall(r"(?m)^\s*([A-Z][A-Za-z0-9]*)\s*(?:[,=({]|$)", body)
    return found

def load_vocab():
    v = {"kinds": defaultdict(set), "rel_only": {}, "codes": set(), "clippy": set(), "oxlint": set(),
         "plugins": set(), "relations": set()}
    for lang in LANGS:
        for path in GIT.ls(TIP, f"crates/ryo/languages/{lang}/src/"):
            if not path.endswith("types.rs") or "/benchmarks/" in path or "_test" in path: continue
            for variants in enum_variants(GIT.show(TIP, path) or "", ["Node", "Token", "Extra", "Field", "Role"]).values():
                for var in variants: v["kinds"][kebab(var)].add(lang)
    v["unique"] = {k: next(iter(ls)) for k, ls in v["kinds"].items() if len(ls) == 1 and "-" in k}
    eng = "crates/ryo/crates/relations/src/domain/relations/collections/relations/"
    v["relations"] = {p[len(eng):].split("/")[0] for p in GIT.ls(TIP, eng) if "/" in p[len(eng):]}
    state = defaultdict(dict)
    for lang in LANGS:
        text = GIT.show(TIP, f"crates/ryo/languages/{lang}/src/inbound/contracts/walk/fillers.rs") or ""
        for m in re.finditer(r"(?m)^\s*(\w+): (\w+) => (\w+);", text): state[m.group(1)][lang] = m.group(3)
    for r in v["relations"]:
        able = [l for l in LANGS if state[r].get(l, "Fill") in ("Fill", "NotYetRead")]
        if len(able) == 1 and state[r].get(able[0], "Fill") == "Fill": v["rel_only"][r] = able[0]
    for lang, linter in (("python", "ruff"), ("rust", "clippy"), ("typescript", "oxlint")):
        pack = f"crates/ryo/languages/{lang}/benchmarks/linters/{linter}/rules/"
        for rid in {p[len(pack):].split("/")[0] for p in GIT.ls(TIP, pack) if "/" in p[len(pack):]}:
            if linter == "ruff": v["codes"].add(rid.lower())
            elif linter == "clippy": v["clippy"].add(rid)
            else:
                plugin, _, rule = rid.partition("."); v["oxlint"].update({rid, rule}); v["plugins"].add(plugin)
    v["plugins"] -= set(LANGS)
    return v

# ---------------------------------------------------------------- scanning one line
STRING = re.compile(r'"((?:[^"\\]|\\.)*)"')
TOKEN = re.compile(r"[A-Za-z0-9_](?:[A-Za-z0-9_.\-/*{}]*[A-Za-z0-9_*])?")
FILENAME = re.compile(r"(?:[\w*./{}-]*[\w*}])?\.([A-Za-z][A-Za-z0-9]{0,4})$")
BENCH = re.compile(r"(^|/)benchmarks?/|(^|/)linters/|cases\.toml|benchmark\.toml|reference_cases|benchmark_contracts|ryo[_-]benchmark")
COMMENT = re.compile(r"^\s*(//|#(?!\[)|\*|--)")

def scan_line(line, v, test=False, catalog=False, brief=False, moved=False, manifest=False):
    """(check, term) for one line: its identifiers, literals and comments."""
    hits = []
    tokens = re.sub(r'(#\[\s*(?:allow|warn|deny|forbid|expect)\([^)]*)clippy::[a-z0-9_]+', r'\1', line)
    tokens = re.sub(r"\[lints\.clippy\]|\bserde_json(?=::)|\btoml(?:_edit)?::", " ", tokens)
    for tok in TOKEN.findall(tokens):
        tok = tok.strip(".-/{}")
        if not tok: continue
        if not brief and BENCH.search(tok.lower()): hits.append(("L4", tok))
        parts = [p for p in re.split(r"[/.{}]", tok) if p]
        if FILENAME.match(tok): parts = parts[:-1]   # an extension is not a word; literals are read below
        for part in parts:
            segs = segments(part)
            if not segs: continue
            multi = len(segs) > 1
            for s in segs:
                if not brief:
                    if s in NAMES: hits.append(("L1", s))
                    elif s in SHORT and multi: hits.append(("L1", s))
                    elif s in ECOSYSTEM: hits.append(("L1", s))
                    elif s in LINTERS or (s in v["plugins"] and multi): hits.append(("L2", s))
                if not brief and s in v["codes"]: hits.append(("L2", s.upper()))
            if not brief and (re.search(r"(^|[^A-Za-z])Go([A-Z_]|$)", part) or (multi and "go" in segs and "_" in part)):
                hits.append(("L1", "go"))
            joined = "-".join(segs)
            if joined.replace("-", "_") in v["rel_only"]:
                hits.append(("L1", f"{joined.replace('-', '_')} (relation only {v['rel_only'][joined.replace('-', '_')]} fills)"))
            snake = "_".join(segs)
            if not brief and multi and "_" in part and snake in v["clippy"]: hits.append(("L2", snake))
            if not brief and "-" in tok and joined in v["oxlint"]: hits.append(("L2", joined))
    if brief: return hits
    for m in MANIFESTS.finditer(line): hits.append(("L1", m.group(2)))
    comment = bool(COMMENT.match(line))
    for m in STRING.finditer(line):
        raw = m.group(1); k = raw.strip()
        pieces = re.findall(r'\\"([^"\\]+)\\"', raw) + ([k] if not re.search(r"\s", k) else [])
        for piece in pieces:
            for word in set(re.findall(r"[a-z][a-z0-9]*(?:-[a-z0-9]+)+", piece)):
                if word in v["unique"]: hits.append(("L1", f'"{word}" ({v["unique"][word]} kind)'))
        if moved and not test and not manifest:
            fm = FILENAME.match(k) if k and not re.search(r"\s", k) else None
            ext = fm.group(1).lower() if fm else ""
            if re.fullmatch(r"\*{0,2}/?\*?\.[A-Za-z0-9]{1,4}", k) and ext in SOURCE_EXT | {"toml", "json", "md"}:
                hits.append(("L1", f'"{k}" (extension or glob)'))
            elif ext in SOURCE_EXT and not re.fullmatch(r"[\w-]+_test\.rs", k):
                hits.append(("L1", f'"{k}" ({ext} source file)'))
        if not test and not comment and not manifest and re.fullmatch(r"[a-z][a-z0-9_-]*", k):
            if k in ("mention", "indent-region", "indent_region") or (not catalog and k.replace("-", "_") in v["relations"] and ("-" in k or "_" in k)):
                hits.append(("L3", f'"{k}" (relation literal)'))
            elif k in v["kinds"] and "-" in k:
                hits.append(("L3", f'"{k}" (kind literal: {",".join(sorted(v["kinds"][k]))})'))
    return hits

def language_feature_lines(lines):
    found = set()
    features = False
    for number, line in enumerate(lines, 1):
        if line.lstrip().startswith("["):
            features = line.partition("#")[0].strip() == "[features]"
        elif features and re.search(r"(?<![a-z])(?:" + NAMED + r")(?![a-z])", line.partition("#")[0], re.I):
            found.add(number)
    return found


def allowed(check, term, crate, place, line):
    if check == "L1" and place.endswith("Cargo.toml") and re.search(r"\blanguage[-_]feature|^\s*lang[-_]", line):
        return False
    for checks, term_re, crate_re, place_re, line_re, _ in ALLOW:
        if check not in checks.split(): continue
        if not (re.search(term_re, term.split(" (")[0].strip('"')) or re.search(term_re, term)): continue
        if re.search(crate_re, crate) and re.search(place_re, place) and re.search(line_re, line): return True
    return False

# ---------------------------------------------------------------- what is scanned
def crates(root):
    for dirpath, dirs, files in os.walk(root):
        dirs.sort()
        rel = os.path.relpath(dirpath, root)
        if "sheet.md" not in files or rel.startswith(("benchmarks", "checks", "di-prototype")): continue
        if open(os.path.join(dirpath, "sheet.md"), errors="replace").readline().startswith("DROPPED"): continue
        yield rel, dirpath

def listing_lines(text, name):
    """(line number, text to read) of a listing or a page."""
    lines = text.split("\n")
    if name == "api.txt":
        for n, raw in enumerate(lines, 1):
            if raw.startswith("# NO LONGER PUBLIC"): return
            if not raw.strip() or raw.lstrip().startswith("#"): continue
            body = raw
            for sep in ("  [", "  -- ", "  @"):
                i = body.find(sep)
                if i >= 0: body = body[:i]
            yield n, body
        return
    if name == "brief.md":
        yield from enumerate(lines, 1)
        return
    fenced = False
    for n, raw in enumerate(lines, 1):
        if raw.lstrip().startswith("```"): fenced = not fenced; continue
        if not fenced: continue
        q = re.search(r"\s{2,}`?@[0-9a-f]{7,40}:(\S+)", raw)
        if q and re.search(r"(^|/)languages/|benchmark", q.group(1)): continue
        body = re.sub(r"\s{2,}`?@\S+.*$", "", raw)
        body = re.sub(r"\s{2,}\[[^\]]*\]\s*$", "", body)
        body = re.sub(r"//.*$", "", body)
        if body.strip(): yield n, body

def moves(crate_dir):
    path = os.path.join(crate_dir, "moves.tsv")
    if not os.path.exists(path): return
    for n, raw in enumerate(open(path, errors="replace"), 1):
        c = raw.rstrip("\n").split("\t")
        if len(c) < 5 or not re.fullmatch(r"[0-9a-f]{7,40}", c[0]): continue
        if c[4] in ("left-behind", "dropped") or c[3] in ("", "-"): continue
        if c[3].startswith(("tools/", "crates/ryo/benchmarks/")): continue
        if c[3].startswith("crates/ryo/crates/languages/") and os.path.basename(crate_dir) != "languages": continue
        yield n, c[0], c[1], c[2], c[3], c[4], (c[5] if len(c) > 5 else "")

def expand(rev, src):
    m = re.search(r"\{([^{}]*,[^{}]*)\}", src)
    if m: return [p for alt in m.group(1).split(",") for p in expand(rev, src[:m.start()] + alt + src[m.end():])]
    if "*" in src:
        return [p for p in GIT.ls(rev, src.split("*")[0]) if fnmatch.fnmatchcase(p, src.replace("**", "*"))]
    return [src]

def ranges(spec, total):
    if not spec.strip(): return range(1, total + 1)
    keep = set()
    for part in spec.split(","):
        a, _, b = part.partition("-")
        if a.strip().isdigit(): keep.update(range(int(a), int(b or a) + 1))
    return sorted(keep)

REWRITE = re.compile(r"\bL(\d+)(?:-(\d+))?\s+(?:«([^»]*)»\s*->\s*«([^»]*)»|(drop)\b)")
def rewrites(note):
    """[(first, last, old, new)] from a row's note; `new` None for a dropped line."""
    return [(int(a), int(b or a), old, None if drop else new) for a, b, old, new, drop in REWRITE.findall(note)]

TESTISH = re.compile(r"(_test\.rs|_test/|/tests?/|/fixtures?[/.]|fixtures\.rs|acceptance\.(rs|feature)|\.feature$|/benches/|/cases\.rs$|\.stderr$)")

# ---------------------------------------------------------------- plants: real inputs, changed in memory only
PLANTS = {
    "a rule code in a listing": ("domain/operators", "api.txt",
                                 "pub fn ryo_operators::kernels::service::f401_unused_import(&self) -> ryo_table::RowCount  [new]"),
    "a language name in a moved file": ("application/execute", None, "    // a Python file's trailing comments are read here"),
    "a language-only relation literal in a domain service": ("domain/plan", "/service.rs", '    if relation == "indent-region" { return; }'),
}

def main():
    v = load_vocab()
    if "--vocab" in sys.argv:
        print(f"kinds {len(v['kinds'])} (one language, two words or more: {len(v['unique'])}); relations {len(v['relations'])}, "
              f"only one language fills {sorted(v['rel_only'].items())}; Ruff codes {len(v['codes'])}, "
              f"Clippy ids {len(v['clippy'])}, Oxlint ids and rule parts {len(v['oxlint'])} (plugins {sorted(v['plugins'])})", file=sys.stderr)
    plant = "--plant" in sys.argv
    found, files_seen, lines_seen, planted_at = [], 0, 0, {}

    def report(crate, place, n, text, origin, **kw):
        nonlocal lines_seen
        lines_seen += 1
        for check, term in scan_line(text, v, brief=place == "brief.md", **kw):
            if crate == "languages" and check not in ("L2", "L4"):
                continue
            if not allowed(check, term, crate, place, text):
                found.append(f"{crate}: {check} {term}  at {origin}:{n}  | {text.strip()[:150]}")

    for crate, d in crates(ROOT):
        for name in ("api.txt", "sheet.md", "spec.md", "brief.md"):
            p = os.path.join(d, name)
            if not os.path.exists(p): continue
            files_seen += 1
            text = open(p, errors="replace").read()
            if plant and (crate, name) == PLANTS["a rule code in a listing"][:2]:
                text = PLANTS["a rule code in a listing"][2] + "\n" + text
                planted_at["a rule code in a listing"] = f"{name}:1"
            for n, line in listing_lines(text, name): report(crate, name, n, line, name)
        for mn, rev, src, spec, dest, change, note in moves(d):
            edits = rewrites(note)
            used = set()
            for path in expand(rev, src):
                text = GIT.show(rev, path)
                if text is None:
                    found.append(f"{crate}: UNREAD {rev}:{path}  (moves.tsv:{mn})"); continue
                files_seen += 1
                test = bool(TESTISH.search(path) or TESTISH.search(dest))
                lines = text.split("\n")
                rows = [n for n in ranges(spec, len(lines)) if 1 <= n <= len(lines)]
                for what, (pcrate, pdest, ptext) in PLANTS.items():
                    if plant and crate == pcrate and pdest != "api.txt" and what not in planted_at and rows and not test \
                            and path.endswith(".rs") and (pdest is None or pdest in dest):
                        lines = lines[:rows[0] - 1] + [ptext] + lines[rows[0] - 1:]
                        planted_at[what] = f"@{rev}:{path}:{rows[0]}"
                feature_lines = language_feature_lines(lines) if dest.endswith("Cargo.toml") else set()
                kw = dict(test=test, moved=True, catalog="/idiomatic-sh-ryo-relations/" in dest, manifest=dest.endswith("Cargo.toml"))
                for n in rows:
                    line, dropped = lines[n - 1], False
                    for k, (a, b, old, new) in enumerate(edits):
                        if not a <= n <= b: continue
                        if new is None: dropped = True; used.add(k)
                        elif old and old in line: line = line.replace(old, new); used.add(k)
                    if dropped: continue
                    if n in feature_lines:
                        found.append(f"{crate}: L1 language-selecting feature at {rev}:{path}:{n} (moves.tsv:{mn})")
                    report(crate, dest, n, line, f"@{rev}:{path} (moves.tsv:{mn} {change})", **kw)
            for k, (a, b, old, new) in enumerate(edits):
                if k not in used:
                    found.append(f"{crate}: STALE rewrite L{a}{'-' + str(b) if b != a else ''} {'drop' if new is None else repr(old)} matches no carried line  (moves.tsv:{mn})")
    ok = True
    if plant:
        for what, (_, _, ptext) in PLANTS.items():
            hit = [f for f in found if f.endswith(ptext.split("  [")[0].strip()[:150])]
            ok &= bool(hit)
            print(f"plant: {what} at {planted_at.get(what, 'NOT PLANTED')}: {'CAUGHT' if hit else 'MISSED'}")
            for f in hit: print(f"    {f}")
            found = [f for f in found if f not in hit]
    for line in found: print(line)
    print(f"leaks: {files_seen} files, {lines_seen} lines scanned; {len(found)} leaks; {len(ALLOW)} allowlist rows", file=sys.stderr)
    sys.exit(1 if found or not ok else 0)

if __name__ == "__main__":
    main()
