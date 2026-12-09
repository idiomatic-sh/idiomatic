#!/usr/bin/env python3
"""stub-workspace.py [CONTRACTS_DIR] [OUT_DIR]: writes a throwaway Cargo workspace that transcribes every crate's api.txt
into Rust (bead ryo-fmx3.1.13.23.4.110), so `cargo check` proves the drafted contracts compile together.

One crate per listing, named and libbed as the listing's header says (`# idiomatic-sh-ryo-table  library ryo_table`); the
languages listing gives nine crates (`ryo_css` .. `ryo_typescript`). Dependencies are exactly the sheet's `IMPORTS:` line
plus the external crates the sheet or the listing names, at the versions of crates/ryo/Cargo.toml at 2a207464c. Each item
sits at its listed path (`ryo_table::table::interface::Tables` -> src/table/interface.rs); an item listed flat at the
root (`ryo_execute::ScanFile`) sits in the file the sheet's `Files` paragraph names for it, else in src/lib.rs, and is
re-exported at the root. Traits get their methods with no default bodies; structs and enums their fields and variants
(an opaque one a private marker field); functions and methods `todo!()` bodies; `-> impl Trait` returns a private
stand-in that implements the trait the same way. A trait impl the listing names without its methods gets the trait's
methods copied (the listings do not repeat them); an associated type is never invented for a listed impl.

Notation only (not contract defects, normalised here): rustdoc's canonical paths (`alloc::vec::Vec`,
`core::ops::function::Fn`, `std::sync::mutex::Mutex`, `rayon_core::thread_pool::ThreadPool`); parameter names (the
listings give types only); the impl generics a listing leaves implicit (`impl Debug for X<A, B>` -> `impl<A, B>`); the
collection templates (`<module>`, `<Relation>`, `<relation>`, `<Variant>`, `<Column>`, `<manifest relation>`), instantiated with
the pinned active catalog; a name of another crate reached through a dependency's root re-export (`ryo_tree::FileTree`
written in a language crate, which imports only `ryo_language`, becomes `ryo_language::FileTree`).
SURFACE 28 Nov (bead ryo-fmx3.1.13.23.4.115): a line under `# NO LONGER PUBLIC` that carries `  -- SURFACE private:` is an item that
is still in the crate but no longer public; it is written `pub(crate)` (its inherent method `pub(crate) fn`, its macro
unexported), and re-exported at most `pub(crate)`. So the check
proves that no other crate reaches a private item (E0603) and that no public signature names one (E0446,
`private_interfaces` and `private_bounds` under -D warnings).
PROFILING 29 Nov (bead ryo-fmx3.1.13.23.4.166): domain/measure is a listing like the others; its `unsafe impl` line (a
`GlobalAlloc`) is written `unsafe impl` with the trait's two required methods.
DATAFLOW 29 Nov (bead ryo-fmx3.1.13.23.4.132): the workspace also holds `idiomatic-sh-ryo-probe` (write_probe), the composition
probe of the three paths, from checks/dataflow_paths.py; check it with `-p idiomatic-sh-ryo-probe` beside the others.
RECHECK-SHARED 29 Nov (bead ryo-fmx3.1.13.23.4.166): a type line's `[derives: Clone, Copy, ..]` tag is written `#[derive(..)]` on the
type (REVIEW-CHECKLIST A7: derive-generated impls are omitted from api.txt); on an enum deriving `Default` the first unit
variant gets `#[default]`.
TM 29 Nov (bead ryo-fmx3.1.13.23.4.138): an impl line's `[FILE src/x/y.rs]` tag writes the impl in that file (a `TryFrom` in a
schemas.rs), and a `macro` line's path writes the `macro_rules!` in that module (`#[macro_export]` still exports it at the root).
The SDK stub's test target also holds COMPOSITION: the SDK's wiring (sheet 5a) as types, each bound it needs asserted.
Re-run (the shell guard wants every package named with -p, not --workspace):
From the contracts root in a POSIX shell:
    set -eu
    work=$(mktemp -d /workspaces/idiomatic-check-target/contracts.XXXXXX)
    git -C /workspaces/idiomatic-public-benchmark show 2a207464c:crates/ryo/Cargo.lock > "$work/Cargo.lock"
    STUB_LOCK="$work/Cargo.lock" python3 checks/stub-workspace.py . "$work/out"
    cd "$work/out"
    for manifest in idiomatic-sh-*/Cargo.toml; do
        package=$(basename "$(dirname "$manifest")")
        RUSTFLAGS='-D warnings' cargo check -p "$package" --all-targets --all-features --offline --target-dir "$work-target"
    done
Acceptance requires every generated product fit and the composition probe to compile without warnings.
The instrumentation package is a separately checked dependency.
Test modules are private and compiled with cfg(test). No crate declares a test-only Cargo feature.
Tests and probes exercise their own crate with local inputs and mocks.
PROBES (bead ryo-fmx3.1.13.23.4.175.2): a crate folder's `tests/fit.rs` (write_fit) is that crate's compile probes: plain
Rust that uses the listed interface the way the moved code must. It is written as the stub package's integration test
`tests/fit.rs`, so it sees the crate only through its public interface and may name only the crate, its `IMPORTS:`
crates, `std` and the stub's external crates (anything else is not a dependency, so the compiler refuses it). The
generator checks both inputs and outputs for suppressions. A probe file holding `#[allow]` or `#[expect]`
is refused here. The languages folder's one `tests/fit.rs` goes into each of the nine language stubs, its crate named through
the alias `lang` (`extern crate ryo_css as lang;`). A probe is checked by the same `cargo check -p <package>
--all-targets`.
UNIT (bead ryo-fmx3.1.13.23.4.175.2): a struct line ending `;` (`pub struct instrumentation::Unmeasured;`
as `cargo public-api` prints a unit struct) is written as a unit struct, so any crate makes its value; a struct line
with no body stays opaque (a private marker field).
OPAQUE 4 Dec: constant initializers use the listed byte and literal constructors, which build their own private markers.
FIXTURES 4 Dec: an impl outside fixtures naming a fixture source is gated with its source.
RELATIONS 4 Dec: transcribe strum counts, iterators and the listed AsRef target.
FIXTURES 4 Dec (M2.113): contract::name constructs the Written variant during const evaluation.
RECEIVERS 4 Dec (M3.46): a typed self parameter keeps its receiver position.
WITNESSES 4 Dec: closures witness FnMut and concrete layer types omit opaque capture bounds (M3.28).
PROBES 4 Dec: the Python, TypeScript and Rust fit targets invoke their own fixture macros."""
import os, re, sys, shutil, collections
import tempfile
import json
import tomllib
from pathlib import Path
import relation_schemas as schemas
from sheet_lines import line_value

ROOT = sys.argv[1] if len(sys.argv) > 1 else os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = sys.argv[2] if len(sys.argv) > 2 else "/workspaces/idiomatic-target/ryo-contract-stubs"
LOCK = os.environ.get("STUB_LOCK")  # crates/ryo/Cargo.lock at 2a207464c, copied in when given
FOLDERS = [ "domain/table", "domain/tree", "domain/symbols", "domain/relations", "domain/operators", "domain/ryoql",
           "domain/plan", "domain/programs", "outbound/scheduler", "outbound/store", "outbound/cache",
           "outbound/language", "outbound/corpus", "application/screen", "application/execute", "application/project",
           "inbound/lint", "inbound/validate", "edges/sdk", "edges/cli", "languages",
           "outbound/profile"]  # inbound/describe dropped 29 Nov (owner: "crate? delete both."); generic instrumentation is built separately; outbound/profile added OPT-IN 29 Nov
LANGUAGES = ["css", "go", "html", "json", "markdown", "python", "rust", "toml", "typescript"]
# crates/ryo/Cargo.toml [workspace.dependencies] at 2a207464c (tracing-subscriber pinned to its Cargo.lock version)
EXTERNAL = {"zerocopy": '{ version = "=0.8.63", features = ["derive"] }', "strum": '{ version = "=0.27.2", features = ["derive"] }', "rayon": '"=1.12.0"', "blake3": '"=1.8.6"', "hashbrown": '"=0.17.1"', "rustc-hash": '"=2.1.3"',
            "thiserror": '"=2.0.20"', "clap": '{ version = "=4.6.6", features = ["color", "derive", "wrap_help"] }',
            "tracing": '"=0.1.44"', "globset": '"=0.4.18"', "ignore": '"=0.4.33"', "regex": '"=1.13.1"',
            "tracing-subscriber": '{ version = "=0.3.23", default-features = false, features = ["fmt", "registry", "std"] }',
            "sysinfo": '{ version = "=0.39.6", default-features = false, features = ["system"] }'}
# Compile dispatch and capture probes against the real independent instrumentation package.
instrumentation_package = Path(schemas.REPO) / "tools/perf/instrumentation/interface"
EXTERNAL["instrumentation"] = '{ package = "idiomatic-instrumentation", path = ' + json.dumps(str(instrumentation_package)) + ' }'
RELATIONS = [(module, entry[0]) for module, entry in schemas.declarations().items()]
NOTATION = [(r"\balloc::boxed::Box\b", "Box"), (r"\balloc::vec::Vec\b", "Vec"), (r"\balloc::string::String\b", "String"),
            (r"\balloc::sync::Arc\b", "std::sync::Arc"), (r"\bcore::result::Result\b", "Result"),
            (r"\bcore::option::Option\b", "Option"), (r"\bcore::ops::function::", "core::ops::"),
            (r"\bcore::ops::drop::Drop\b", "core::ops::Drop"), (r"\bstd::sync::mutex::Mutex\b", "std::sync::Mutex"),
            (r"\brayon_core::thread_pool::ThreadPool\b", "rayon::ThreadPool"),
            (r"\bcore::iter::traits::iterator::Iterator\b", "core::iter::Iterator")]
STD_METHODS = {"Clone": ["fn clone(&self) -> Self"], "Default": ["fn default() -> Self"],
               "Debug": ["fn fmt(&self, _f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result"],
               "Display": ["fn fmt(&self, _f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result"],
               "Drop": ["fn drop(&mut self)"], "Copy": [], "Eq": [], "Error": [], "Send": [], "Sync": [],
               "PartialEq": ["fn eq(&self, _other: &Self) -> bool"], "Hash": ["fn hash<H: core::hash::Hasher>(&self, _state: &mut H)"],
               "FromIterator": ["fn from_iter<T: IntoIterator<Item = {target}>>(_iter: T) -> Self"],
               "AsRef": ["fn as_ref(&self) -> &{target}"], "EnumCount": [],
               "IntoEnumIterator": ["fn iter() -> Self::Iterator"],
               "ExactSizeIterator": ["fn len(&self) -> usize"],
               "DoubleEndedIterator": ["fn next_back(&mut self) -> Option<Self::Item>"],
               "Iterator": ["fn next(&mut self) -> Option<Self::Item>"],
               # PICKS 29 Nov (dataflow D3, D4): the order a `BTreeMap` key needs, as impl lines
               "PartialOrd": ["fn partial_cmp(&self, _other: &Self) -> core::option::Option<core::cmp::Ordering>"],
               "Ord": ["fn cmp(&self, _other: &Self) -> core::cmp::Ordering"],
               # PROFILING 29 Nov: domain/measure's `CountingAllocator` (an `unsafe impl` line)
               "GlobalAlloc": ["unsafe fn alloc(&self, _l: core::alloc::Layout) -> *mut u8",
                               "unsafe fn dealloc(&self, _p: *mut u8, _l: core::alloc::Layout)"]}
STD_IMPLS = set(STD_METHODS) | {"From", "TryFrom"}

# ------------------------------------------------------------------ text helpers
def norm(s):
    for a, b in NOTATION: s = re.sub(a, b, s)
    return s

def balanced(s, i):
    """s[i] opens ( [ { or <; return the index after its match. `->` is not an angle."""
    pairs = {"(": ")", "[": "]", "{": "}", "<": ">"}
    stack = []
    j = i
    while j < len(s):
        c = s[j]
        if c == "-" and j + 1 < len(s) and s[j + 1] == ">": j += 2; continue
        if c in pairs: stack.append(pairs[c])
        elif c in ")]}>":
            if stack and stack[-1] == c: stack.pop()
            if not stack: return j + 1
        j += 1
    return len(s)

def split_top(s, sep=","):
    out, depth, cur, j = [], 0, "", 0
    while j < len(s):
        c = s[j]
        if c == "-" and s[j:j + 2] == "->": cur += "->"; j += 2; continue
        if c in "([{<": depth += 1
        elif c in ")]}>": depth -= 1
        if c == sep and depth == 0: out.append(cur.strip()); cur = ""
        else: cur += c
        j += 1
    if cur.strip(): out.append(cur.strip())
    return out

def find_top(s, word):
    """index of `word` at depth 0 (word-bounded), or -1"""
    depth, j = 0, 0
    while j < len(s):
        c = s[j]
        if c == "-" and s[j:j + 2] == "->": j += 2; continue
        if c in "([{<": depth += 1
        elif c in ")]}>": depth -= 1
        elif depth == 0 and s.startswith(word, j) and (j == 0 or not (s[j - 1].isalnum() or s[j - 1] == "_")) \
                and (j + len(word) >= len(s) or not (s[j + len(word)].isalnum() or s[j + len(word)] == "_")):
            return j
        j += 1
    return -1

def gen_names(gen):
    """'<'a, S: Tables + 'b, D = ()>' -> ["'a", "S", "D"]"""
    if not gen: return []
    return [re.split(r"[:=]", p)[0].strip() for p in split_top(gen[1:-1])]

def gen_decl(gen):
    """impl-header form of a generics list: defaults removed"""
    if not gen: return ""
    return "<" + ", ".join(re.split(r"\s*=\s*", p)[0] for p in split_top(gen[1:-1])) + ">"

def gen_args(gen):
    names = gen_names(gen)
    return "<" + ", ".join(names) + ">" if names else ""

PATH_RE = r"[A-Za-z_][A-Za-z0-9_]*(?:::[A-Za-z_][A-Za-z0-9_]*)*"

def camel(snake): return "".join(w.capitalize() for w in snake.split("_"))

# ------------------------------------------------------------------ crates and their listings
class Crate:
    def __init__(s, folder, pkg, lib, sheet, lines):
        s.folder, s.pkg, s.lib, s.sheet, s.lines = folder, pkg, lib, sheet, lines
        s.deps, s.external = [], set()
        s.defs = {}            # full path -> Def
        s.byname = collections.defaultdict(list)
        s.impls = []           # Impl
        s.free = []            # (modpath, code)
        s.uses = []            # (modpath, target, alias)
        s.mods = set()
        s.macros = []
        s.consts = []
        s.files = {}           # item name -> module path from the sheet's Files paragraph
        s.hidden = 0
        s.flat = False
        s.priv_uses = set()    # re-exports of private items: written `pub(crate) use` (SURFACE 28 Nov)

class Def:
    def __init__(s, kind, path, gen="", body="", bounds="", where="", attrs=""):
        s.kind, s.path, s.gen, s.body, s.bounds, s.where, s.attrs = kind, path, gen, body, bounds, where, attrs
        s.name = path.split("::")[-1]
        s.variants = []        # (name, payload)
        s.fields = []          # (name, type)  for public-api style field lines
        s.methods = []         # trait methods: (name, gen, params, ret, where, selfkind)
        s.assoc = []           # trait associated types: (name, gen, bounds, where)
        s.consts = []          # trait consts: (name, type)
        s.inherent = []        # inherent methods: Method
        s.inh_consts = []      # inherent consts: (name, type)
        s.mod = path.split("::")[1:-1]
        s.private = False

class Impl:
    def __init__(s, crate, gen, trait, self_ty, where, line):
        s.crate, s.gen, s.trait, s.self_ty, s.where, s.line = crate, gen, trait, self_ty, where, line
        s.methods, s.assoc, s.consts = [], [], []
        s.mod = []

class Method:
    def __init__(s, name, gen, params, ret, where, const=False):
        s.name, s.gen, s.params, s.ret, s.where, s.const = name, gen, params, ret, where, const

PRIV = set()       # (path of the listing, line number) of a private item (SURFACE 28 Nov)
FILEMARK = {}      # (path of the listing, line number) -> module path: an impl line's `[FILE src/x/y.rs]` (TM 29 Nov)
def is_priv(c, n): return (c.listing, n) in PRIV

def read_listing(path):
    out = []
    gone = False
    point_enums = set()
    for n, raw in enumerate(open(path, errors="replace"), 1):
        if raw.startswith("# NO LONGER PUBLIC"): gone = True; continue
        if gone:
            if raw.startswith("#"):
                continue
            entry, _, note = raw.rstrip().partition("  -- ")
            declaration = re.fullmatch(r"pub enum ([\w:]+Point)", entry)
            if declaration and note.startswith("SURFACE private"):
                point_enums.add(declaration[1])
            point_variant = any(entry.startswith("pub enum " + parent + "::") for parent in point_enums)
            if note.startswith("SURFACE private") or (point_variant and note.startswith('"')):
                out.append((n, entry))
                PRIV.add((path, n))
            continue
        line = raw.rstrip("\n")
        if not line.strip() or (line.lstrip().startswith("#") and not line.lstrip().startswith("#[")): continue
        if "  -- " in line: continue                       # an item the listing marks dropped
        body = re.split(r"  \[", line, maxsplit=1)[0].rstrip()
        dm = re.search(r"\[derives: ([\w:, ]+)\]", line)   # RECHECK-SHARED 29 Nov: A7: a type's derives, written on its own line
        if dm and re.match(r"^pub (struct|enum) ", body):
            # Error messages are deliberately absent from the listing. Its explicit Display
            # and Error implementations carry that contract in the generated fit.
            derives = [part.strip() for part in dm[1].split(",") if part.strip() != "thiserror::Error"]
            if derives:
                body = f"#[derive({', '.join(derives)})] " + body
        fm = re.search(r"\[FILE src/([A-Za-z0-9_/]+)\.rs\]", line)
        if fm: FILEMARK[(path, n)] = fm.group(1).split("/")
        out.append((n, body))
    return out

def imports_of(sheet):
    text = open(sheet, errors="replace").read()
    value = line_value(text, "IMPORTS")
    if not value: sys.exit(f"{sheet}: no IMPORTS: line")
    body = re.sub(r"\(.*?\)", "", value).replace("`", "")
    if re.match(r"\s*none\b", body, re.I): return []
    return [re.sub(r"[^a-z_]", "", w.strip().split("/")[-1].lower()) for w in re.split(r"[,;]", body) if w.strip()]

def files_map(sheet, lib):
    """item name -> module path, from the sheet's **Files paragraph (TM/DOMAIN 28 Nov): the last non-test `x.rs` path
    named before a backticked UpperCamel name. Relative paths resolve against the last full path that has their first
    directory."""
    text = open(sheet, errors="replace").read()
    m = re.search(r"^\*\*Files.*?(?=^#{2,} |\Z)", text, re.M | re.S)
    if not m: return {}
    para = m.group(0)
    full, last, out = [], None, {}
    for tok in re.finditer(r"`([^`]+)`", para):
        t = tok.group(1).strip()
        if re.fullmatch(r"[A-Za-z0-9_./{}, +-]+\.rs", t) and "{" not in t and "+" not in t:
            p = t
            if not p.startswith("src/"):
                first = p.split("/")[0]
                base = None
                for f in reversed(full):
                    parts = f.split("/")
                    if "/" in p and first in parts[:-1]:
                        base = "/".join(parts[:parts.index(first)]) + "/" + p; break
                if base is None and full and "/" not in p:
                    base = "/".join(full[-1].split("/")[:-1]) + "/" + p
                if base is None: continue
                p = base
            full.append(p)
            if not re.search(r"_test\.rs$|/fixtures/|fixtures\.rs$", p): last = p
            continue
        n = re.fullmatch(r"(?:" + lib + r"::)?([A-Z][A-Za-z0-9_]*)(?:<.*>)?", t)
        if n and last and n.group(1) not in out:
            mod = last[len("src/"):-len(".rs")].split("/")
            if mod == ["lib"]: mod = []
            out[n.group(1)] = mod
    return out

def load():
    crates, bylib = [], {}
    for folder in FOLDERS:
        d = os.path.join(ROOT, folder)
        lines = read_listing(os.path.join(d, "api.txt"))
        head = open(os.path.join(d, "api.txt")).readline()
        sheet = os.path.join(d, "sheet.md")
        if folder == "languages":
            for lang in LANGUAGES:
                lib = "ryo_" + lang
                mine = []
                indent_owner = None
                for n, b in lines:
                    if b.startswith("    ") and indent_owner == lib: mine.append((n, b)); continue
                    owner = None
                    mm = re.match(r"^(?:#\[[^\]]*\]\s*)*(?:pub(?: const)? (?:fn|struct|enum|mod|const|trait|type|use) |impl\S* )(ryo_[a-z_]+)::", b)  # HANDOFF 29 Nov: a `[derives:]` line starts `#[derive(..)]`
                    if mm: owner = mm.group(1)
                    if b.startswith("impl"):
                        # A foreign trait/target can still belong to the provider whose local type is its input.
                        body = b[4:].lstrip()
                        if body.startswith("<"):
                            body = body[balanced(body, 0):].strip()
                        sep = find_top(body, "for")
                        target = body[sep + 3:].strip() if sep >= 0 else body
                        target_lib = target.partition("::")[0]
                        if target_lib.removeprefix("ryo_") in LANGUAGES:
                            owner = target_lib
                        else:
                            providers = {name for name in re.findall(r"\bryo_(\w+)::", body) if name in LANGUAGES}
                            if len(providers) == 1:
                                owner = "ryo_" + providers.pop()
                    indent_owner = owner
                    if owner == lib: mine.append((n, b))
                c = Crate(folder, "idiomatic-sh-ryo-" + lang, lib, sheet, mine)
                c.listing = os.path.join(d, "api.txt")
                crates.append(c); bylib[lib] = c
            continue
        m = re.match(r"#\s*(\S+)\s+library\s+(\S+)", head)
        c = Crate(folder, m.group(1), m.group(2), sheet, lines)
        c.listing = os.path.join(d, "api.txt")
        header = "".join(l for l in open(os.path.join(d, "api.txt")) if l.startswith("#"))[:20000]
        c.flat = bool(re.search(r"re-exports every (listed )?(item|one)[^.]*flat", header.replace("\n#", " ")))
        crates.append(c); bylib[c.lib] = c
    byfolder = {c.folder.split("/")[-1]: c for c in crates if c.folder != "languages"}
    for c in crates:
        deps = imports_of(c.sheet)
        for d in deps:
            if d == "languages":
                c.deps += [bylib["ryo_" + l] for l in LANGUAGES]
            elif d in {"measure", "instrumentation"}: c.external.add("instrumentation")
            elif d in byfolder: c.deps.append(byfolder[d])
        text = open(c.sheet, errors="replace").read() + "\n".join(b for _, b in c.lines)
        for ext in EXTERNAL:
            w = ext.replace("-", "_")
            if re.search(r"`" + re.escape(ext) + r"`|`" + re.escape(w) + r"`|\b" + re.escape(w) + r"::", text):
                c.external.add(ext)
        if re.search(r"\brayon_core::", text): c.external.add("rayon")
        c.files = files_map(c.sheet, c.lib) if c.folder != "languages" else {}
    return crates, bylib

# ------------------------------------------------------------------ templates
def expand_templates(c, n, b):
    """the collection's template lines, one per declared member (notation, see the docstring)"""
    if "<manifest relation>" in b:
        return [(n, b.replace("<manifest relation>", mod).replace("ManifestReader<Item,",
                    f"ManifestReader<ryo_relations::{mod}::{item},"))
                for mod, item in RELATIONS if schemas.declarations()[mod][1] == "manifest"]
    if re.search(r"\(the \d+-relation family\)", b) and b.startswith("pub use "):
        out = []
        for mod, item in RELATIONS:
            for suffix in ("", "Row", "Column"): out.append((n, f"pub use ryo_relations::{mod}::{item}{suffix}"))
        return out
    if "Rows<Row> for every row type of the catalog" in b:
        rows = " + ".join(f"ryo_relations::Rows<ryo_relations::{mod}::{item}Row>" for mod, item in RELATIONS)
        return [(n, b.replace("Rows<Row> for every row type of the catalog", rows))]
    if "Fillers::<relation>" in b:
        return [(n, re.sub(r"\b(?:ryo_relations::)?Rows<Row>", f"ryo_relations::Rows<ryo_relations::{mod}::{item}Row>",
                           b.replace("<relation>", mod)))
                for mod, item in RELATIONS if "form Filled" in schemas.item_macro(mod)]
    if not re.search(r"<module>|<Relation>|<relation>|<Variant>|<Column>", b): return [(n, b)]
    out = []
    for mod, item in RELATIONS:
        if "OptionalCapability::<Variant>" in b and schemas.declarations()[mod][2] != "optional":
            continue
        x = b.replace("<module>", mod).replace("<Relation>", item).replace("<relation>", mod).replace("<Variant>", item)
        fields = []
        for field, _, ty in schemas.columns(mod):
            path = "ryo_table::ByteSpan" if ty == "Span" else "ryo_relations::" + ty
            fields.append(f"pub {field}: {path}")
        x = x.replace("{ one pub field per column }", "{ " + ", ".join(fields) + " }")
        if "<Column>" in x:   # the column enum's one variant per column (ENUMS 28 Nov): the sample row's two columns
            out += [(n, x.replace("<Column>", col)) for _, col, _ in schemas.columns(mod)]
            continue
        out.append((n, x))
    return out

# ------------------------------------------------------------------ parsing
def resolve_owner(c, owner_path):
    """the Def an `owner::name` line hangs from, or None for a module"""
    if owner_path in c.defs: return c.defs[owner_path]
    name = owner_path.split("::")[-1]
    if not name[:1].isupper(): return None
    cands = c.byname.get(name, [])
    if len(cands) == 1: return cands[0]
    for d in cands:
        if d.path.endswith(owner_path.split("::", 1)[-1]): return d
    return cands[0] if cands else None

def parse_fn(rest):
    """`PATH<G>(P) -> R where W` -> (path, gen, params, ret, where)"""
    m = re.match(PATH_RE, rest)
    path = m.group(0); i = m.end(); gen = ""
    if i < len(rest) and rest[i] == "<":
        e = balanced(rest, i); gen = rest[i:e]; i = e
    params = []
    if i < len(rest) and rest[i] == "(":
        e = balanced(rest, i); params = split_top(rest[i + 1:e - 1]); i = e
    tail = rest[i:].strip(); ret = ""; where = ""
    w = find_top(tail, "where")
    if w >= 0: where = tail[w + 5:].strip(); tail = tail[:w].strip()
    if tail.startswith("->"): ret = tail[2:].strip()
    return path, gen, params, ret, where

def first_pass(c):
    """definitions (struct, enum, trait, type alias defs) so owners resolve"""
    exp = []
    for n, b in c.lines:
        exp += expand_templates(c, n, norm(b))
    c.lines = exp
    for n, b in c.lines:
        attrs = ""
        a = re.match(r"^(#\[[^\]]*\]\s*)+", b)
        if a: attrs = a.group(0).strip(); b = b[a.end():]
        m = re.match(r"^pub (struct|enum|trait|union) (" + PATH_RE + r")(.*)$", b)
        if not m: continue
        kind, path, rest = m.groups()
        if rest.startswith("::"): continue                                        # grouped variants
        segs = path.split("::")
        parent = "::".join(segs[:-1])
        pd = c.defs.get(parent) or (resolve_owner(c, parent) if segs[-2][:1].isupper() else None)
        if kind == "enum" and segs[-2][:1].isupper() and pd is not None: continue   # a variant
        if path.endswith("::{") or "{" in segs[-1]: continue
        gen = ""
        rest = rest.strip()
        if rest.startswith("<"):
            e = balanced(rest, 0); gen = rest[:e]; rest = rest[e:].strip()
        body, bounds, where = "", "", ""
        if kind == "trait":
            w = find_top(rest, "where")
            if w >= 0: where = rest[w + 5:].strip(); rest = rest[:w].strip()
            if rest.startswith(":"): bounds = rest[1:].strip()
        else:
            if rest.startswith("{") or rest.startswith("("):
                e = balanced(rest, 0); body = rest[:e]; rest = rest[e:].strip()
            if rest.startswith("where"): where = rest[5:].strip()
            if kind == "struct" and not body and rest == ";": body = ";"   # UNIT: `pub struct X;`, a unit struct
        d = Def(kind, path, gen, body, bounds, where, attrs)
        d.line = n
        d.private = is_priv(c, n)
        c.defs[path] = d; c.byname[d.name].append(d)

def second_pass(c, crates_by_lib):
    cur = None   # the open impl
    for n, b in c.lines:
        attrs = ""
        a = re.match(r"^(#\[[^\]]*\]\s*)+", b)
        if a: attrs = a.group(0).strip(); b = b[a.end():]
        if b.startswith("    ") and not b.strip().startswith("pub"):
            # an indented variant (languages listing)
            if c._last_enum is not None: c._last_enum.variants.append((b.strip(), ""))
            continue
        if b.startswith("impl"):
            cur = parse_impl(c, b, n); continue
        if b.startswith("unsafe impl"):   # PROFILING 29 Nov: `unsafe impl GlobalAlloc` (domain/measure)
            cur = parse_impl(c, b[len("unsafe "):], n); cur.unsafe = True; continue
        m = re.match(r"^pub mod (" + PATH_RE + r")$", b)
        if m: c.mods.add(tuple(m.group(1).split("::")[1:])); continue
        m = re.match(r"^(?:pub )?macro (" + PATH_RE + r")!$", b)
        if m: c.macros.append((m.group(1).split("::")[-1], is_priv(c, n), tuple(m.group(1).split("::")[1:-1]))); continue
        m = re.match(r"^pub use (.+)$", b)
        if m:
            parse_use(c, m.group(1).strip())
            if is_priv(c, n): c.priv_uses.add(len(c.uses) - 1)
            continue
        m = re.match(r"^pub (struct|enum|trait|union) (" + PATH_RE + r")(.*)$", b)
        if m:
            kind, path, rest = m.groups()
            g = re.match(r"^::\{(.*)\}$", rest.strip())
            if g:
                d = resolve_owner(c, path)
                for v in split_top(g.group(1)): d.variants.append((v.strip(), ""))
                continue
            if path in c.defs and c.defs[path].line == n:
                c._last_enum = c.defs[path] if kind == "enum" else None
                continue
            if kind == "enum": add_variant(c, path, rest.strip(), n); continue
        m = re.match(r"^pub (?:enum )?(" + PATH_RE + r")::\{(.*)\}$", b)
        if m:
            d = resolve_owner(c, m.group(1))
            for v in split_top(m.group(2)): d.variants.append((v.strip(), ""))
            continue
        if re.match(r"^pub (const fn|fn|const) " + PATH_RE + r"$", b):
            UNSTATED.append(f"{c.lib}: line {n}: {b}"); continue                    # listed by name, no signature
        m = re.match(r"^pub (const fn|fn) (.+)$", b)
        if m:
            add_fn(c, m.group(2), m.group(1) == "const fn", cur, n); continue
        m = re.match(r"^pub const (" + PATH_RE + r"): (.+)$", b)
        if m:
            path, ty = m.groups()
            owner = "::".join(path.split("::")[:-1]); name = path.split("::")[-1]
            d = resolve_owner(c, owner)
            if d is not None and d.kind == "trait": d.consts.append((name, ty))
            elif d is not None: d.inh_consts.append((name, ty, is_priv(c, n)))
            else: c.consts.append((path.split("::")[1:-1], name, ty, is_priv(c, n)))
            continue
        m = re.match(r"^pub type (" + PATH_RE + r")(.*)$", b)
        if m:
            path, rest = m.groups()
            rest = rest.strip()
            g = re.match(r"^<", rest)
            if g and re.match(r"^::([A-Za-z_][A-Za-z0-9_]*)", rest[balanced(rest, 0):]):
                # an impl's associated type on a generic Self: `Owner<'n>::Name = T`
                e = balanced(rest, 0); after = rest[e:]
                name = re.match(r"^::([A-Za-z_][A-Za-z0-9_]*)", after).group(1)
                path = path + "::" + name; rest = after[2 + len(name):].strip()
            owner = "::".join(path.split("::")[:-1]); name = path.split("::")[-1]
            d = resolve_owner(c, owner)
            rest = rest.strip(); gen = ""
            if rest.startswith("<"):
                e = balanced(rest, 0); gen = rest[:e]; rest = rest[e:].strip()
            if d is not None and d.kind == "trait":
                where = ""
                w = find_top(rest, "where")
                if w >= 0: where = rest[w + 5:].strip(); rest = rest[:w].strip()
                bounds = rest[1:].strip() if rest.startswith(":") else ""
                d.assoc.append((name, gen, bounds, where))
            elif d is not None and rest.startswith("="):
                im = cur if cur is not None and cur.self_def is d else None
                if im is None:
                    im = next((i for i in reversed(c.impls) if getattr(i, "self_def", None) is d and i.trait), None)
                im.assoc.append((name, gen, rest[1:].strip()))
            else:
                c.free.append((path.split("::")[1:-1], f"{vis(is_priv(c, n))}type {name}{gen} {rest};"))
            continue
        m = re.match(r"^pub (" + PATH_RE + r")(.*)$", b)
        if m:
            path, rest = m.groups()
            segs = path.split("::")
            rest = rest.strip()
            if rest.startswith(":") and not rest.startswith("::"):
                # a field line: Owner::field: T, or Enum::Variant::field: T
                owner = "::".join(segs[:-1]); fname = segs[-1]
                d = resolve_owner(c, owner)
                if d is not None and d.kind in ("struct", "union"):
                    d.fields.append((fname, rest[1:].strip())); continue
                ed = resolve_owner(c, "::".join(segs[:-2]))
                vname = segs[-2]
                for i, (v, p) in enumerate(ed.variants):
                    if v == vname:
                        inner = p[1:-1].strip() if p.startswith("{") else ""
                        ed.variants[i] = (v, "{ " + (inner + ", " if inner else "") + f"{fname}: {rest[1:].strip()}" + " }")
                continue
            add_variant(c, path, rest, n); continue
        raise SystemExit(f"{c.lib}: line {n}: not understood: {b[:160]}")

def add_variant(c, path, rest, n):
    segs = path.split("::")
    d = resolve_owner(c, "::".join(segs[:-1]))
    if d is None: raise SystemExit(f"{c.lib}: line {n}: no enum for variant {path}")
    d.variants.append((segs[-1], rest))

def parse_use(c, body):
    m = re.match(r"^(" + PATH_RE + r")\s*=\s*(.+)$", body)
    if m:  # sdk form: `pub use ryo::linter::Name = ryo_lint::Name`
        place = m.group(1).split("::"); target = m.group(2).strip()
        alias = place[-1] if place[-1] != target.split("::")[-1].rstrip("!") else ""
        c.uses.append((place[1:-1], target, alias)); return
    m = re.match(r"^(" + PATH_RE + r"!?)\s+as\s+([A-Za-z_0-9]+)$", body)
    if m:
        c.uses.append(([], m.group(1), m.group(2))); return
    c.uses.append(([], body, ""))

def parse_impl(c, b, n):
    rest = b[4:]
    gen = ""
    if rest.startswith("<"):
        e = balanced(rest, 0); gen = rest[:e]; rest = rest[e:]
    rest = rest.strip()
    where = ""
    w = find_top(rest, "where")
    if w >= 0: where = rest[w + 5:].strip(); rest = rest[:w].strip()
    f = find_top(rest, "for")
    if f >= 0: trait, self_ty = rest[:f].strip(), rest[f + 3:].strip()
    else: trait, self_ty = "", rest
    selves = [self_ty]
    g = re.match(r"^(" + PATH_RE + r")::\{(.*)\}$", self_ty)
    if g: selves = [g.group(1) + "::" + x.strip() for x in split_top(g.group(2))]
    first = None
    for s in selves:
        im = Impl(c, gen, trait, s, where, n)
        base = re.match(PATH_RE, s)
        base = base.group(0) if base else ""
        im.self_def = resolve_owner(c, base) if base.startswith(c.lib + "::") else None
        if im.self_def is not None and not gen:
            # implicit generics (`impl Debug for X<A, B>`): the struct's own parameters
            args = re.search(r"<(.*)>$", s)
            if args and any(re.fullmatch(r"[A-Z][A-Za-z0-9]*", a.strip()) for a in split_top(args.group(1))):
                im.gen = gen_decl(im.self_def.gen)
        im.mod = im.self_def.mod if im.self_def is not None else []
        c.impls.append(im)
        first = first or im
    return first

def add_fn(c, rest, const, cur, n):
    path, gen, params, ret, where = parse_fn(rest)
    segs = path.split("::")
    owner = "::".join(segs[:-1]); name = segs[-1]
    d = resolve_owner(c, owner) if segs[-2][:1].isupper() else None
    meth = Method(name, gen, params, ret, where, const)
    meth.private = is_priv(c, n)
    if d is None:
        if segs[-2][:1].isupper(): raise SystemExit(f"{c.lib}: line {n}: no owner for {path}")
        c.free.append((segs[1:-1], meth)); return
    if d.kind == "trait":
        d.methods.append(meth); return
    # a method of a type: the open impl for that type if its trait has the method, else inherent
    if cur is not None and getattr(cur, "self_def", None) is d and cur.trait:
        tm = trait_method_names(c, cur.trait)
        if tm is None or name in tm:
            cur.methods.append(meth); return
    d.inherent.append(meth)

UNSTATED = []
TRAITS = {}   # trait name -> (crate, Def), filled after the first passes

def trait_def(c, trait):
    base = re.match(PATH_RE, trait).group(0)
    name = base.split("::")[-1]
    lib = base.split("::")[0]
    if lib == c.lib or lib == "crate":
        d = resolve_owner(c, base)
        if d is not None and d.kind == "trait": return d
    for key in ((lib, name),):
        if key in TRAITS: return TRAITS[key]
    cands = [v for (l, nm), v in TRAITS.items() if nm == name]
    return cands[0] if len(cands) == 1 else None

def trait_method_names(c, trait):
    name = re.match(PATH_RE, trait).group(0).split("::")[-1]
    if name in STD_METHODS or name in ("From", "TryFrom"):
        return {re.search(r"\bfn (\w+)", m).group(1) for m in STD_METHODS.get(name, [])} | ({"from"} if name == "From" else set()) | ({"try_from"} if name == "TryFrom" else set())
    d = trait_def(c, trait)
    return {m.name for m in d.methods} if d else None

# ------------------------------------------------------------------ emitting
def params_code(params):
    out = []
    k = 0
    for p in params:
        p = p.strip()
        if re.match(r"^(?:mut )?self\s*:(?!:)", p) or p in ("self", "mut self") or re.fullmatch(r"&('\w+ )?(mut )?self", p): out.append(p); continue
        if p == "..": out.append("..")   # unstated parameters: the compiler refuses them
        else: out.append(f"_a{k}: {p}"); k += 1
    return ", ".join(out)

def vis(private): return "pub(crate) " if private else "pub "

def sig(m, pub=True):
    w = f" where {m.where}" if m.where else ""
    r = f" -> {m.ret}" if m.ret else ""
    v = vis(getattr(m, "private", False)) if pub else ""
    return f"{v}{'const ' if m.const else ''}fn {m.name}{m.gen}({params_code(m.params)}){r}{w}"

def body_for(c, ret, mod):
    """a body: todo!(), or a stand-in value when the return is `impl Trait`"""
    if ret and re.search(r"\bimpl\s", ret):
        return "{ " + standin_value(c, ret, mod) + " }"
    return "{ todo!() }"

def standin_value(c, ret, mod):
    ret = ret.strip()
    ok = re.match(r"^Result<(.*)>$", ret)
    if ok and len(split_top(ok.group(1), ",")) == 2 and split_top(ok.group(1), ",")[0].strip().startswith("impl "):
        # `Result<impl Trait, E>` (edges/sdk `cache::at`, ledger L79): the stand-in inside `Ok`
        return "Ok(" + standin_value(c, split_top(ok.group(1), ",")[0], mod) + ")"
    m = re.match(r"^impl\s+(.*)$", ret)
    if not m:
        # an `impl Trait` inside another type, e.g. ProgressLine<impl Layer<S>>
        # an `impl Trait` of another crate inside a type: that crate's own stand-in type
        concrete = re.sub(r"impl tracing_subscriber::Layer<[^>]*>(?:\s*\+\s*use<[^>]*>)?", "tracing_subscriber::layer::Identity", ret)
        if concrete != ret and "impl " not in concrete:
            c.stand_in_fn.add(tuple(mod))
            return f"stand_in::<{concrete}>()"
        return "todo!()"
    bounds = [b.strip() for b in split_top(m.group(1), "+")]
    for b in bounds:
        call = re.match(r"^(?:(?:core|std)::ops::)?FnMut\(", b)
        if call:
            start = call.end() - 1
            args = split_top(b[start + 1:balanced(b, start) - 1])
            return "|" + ", ".join(f"_: {arg}" for arg in args) + "| todo!()"
        it = re.match(r"^(?:core::iter::|std::iter::)?Iterator<Item\s*=\s*(.*)>$", b)
        if it: return f"core::iter::empty::<{it.group(1)}>()"
        it = re.match(r"^IntoIterator<Item\s*=\s*(.*)>$", b)
        if it: return f"core::iter::empty::<{it.group(1)}>()"
    traits = [b for b in bounds if not b.startswith(("'", "use<")) and b not in ("Send", "Sync", "Copy", "Clone")]
    c.hidden += 1
    name = f"StandIn{c.hidden}"
    c.standins.append((mod, name, traits, "Copy" in bounds))
    return name

def emit_trait(c, d):
    lines = []
    sup = f": {d.bounds}" if d.bounds else ""
    w = f" where {d.where}" if d.where else ""
    if "sealed::Sealed" in d.bounds: lines.append("pub(crate) mod sealed { pub trait Sealed {} }")
    lines.append(f"{d.attrs + ' ' if d.attrs else ''}{vis(d.private)}trait {d.name}{d.gen}{sup}{w} {{")
    for name, gen, bounds, where in d.assoc:
        lines.append(f"    type {name}{gen}{': ' + bounds if bounds else ''}{' where ' + where if where else ''};")
    for name, ty in d.consts:
        lines.append(f"    const {name}: {ty};")
    for m in d.methods:
        lines.append(f"    {sig(m, pub=False)};")
    lines.append("}")
    return "\n".join(lines)

def phantom(gen, copy=False):
    names = gen_names(gen)
    if not names: return "()"
    parts = []
    for nm in names:
        parts.append(f"&{nm} ()" if nm.startswith("'") else nm)
    return f"core::marker::PhantomData<({', '.join(parts)},)>" if len(parts) == 1 and parts[0].startswith("&") else \
        ("(" + ", ".join(f"core::marker::PhantomData<{p}>" if p.startswith("&") or p == "I" or copy else p for p in parts) + ("," if len(parts) == 1 else "") + ")")
# RECHECK-SHARED 29 Nov: a struct the listing makes `Copy` (an `impl Copy` line or a `[derives: .., Copy]` note) holds every type
# parameter as `PhantomData`: the store's `WorkerReader<'t, P, I>` is one pointer to its table, whatever its pool `P` is
def is_copy(c, d):
    return "Copy" in (d.attrs or "") or any(getattr(i, "self_def", None) is d and (i.trait or "").split("<")[0].endswith("Copy") for i in c.impls)
# PROFILING 29 Nov: an opaque struct's kit parameter `I` (the injected instruments) is held as `PhantomData<I>`, not by value:
# the listing says only that the struct is generic over the kit; a value field would make a `Copy` reader (the store's
# `WorkerReader<'t, I>`) uncopyable and ask `I: 't` of every borrow, which the real type (a pointer to its table) does not

def constant_input(ctor):
    """A usable constant argument for a scalar constructor in the listing."""
    if not isinstance(ctor, Method) or not ctor.const or len(ctor.params) != 1:
        return None
    param = ctor.params[0]
    if re.fullmatch(r"&(?:'\w+ )?\[u8; N\]", param):
        return 'b""'
    array = re.fullmatch(r"\[u8; (.+)\]", param)
    if array:
        return f"[0; {array[1]}]"
    return None


def const_result(c, ctor):
    """The opaque data record constructed by a listed module-level byte constructor."""
    if constant_input(ctor) is None:
        return None
    path = ctor.ret.partition("<")[0]
    if not path.startswith(c.lib + "::"):
        return None
    d = resolve_owner(c, path)
    if d and d.kind == "struct" and not d.body and not d.fields:
        return d
    return None


def emit_struct(c, d):
    w = f" where {d.where}" if d.where else ""
    a = ((d.attrs + " ") if d.attrs else "")
    if "zerocopy::IntoBytes" in a:
        a = "#[repr(C)] " + a
    if d.path == "ryo_language::connection::concepts::vocabulary::types::ParseConfigurationIdentity" and not d.body and d.gen == "<'a>":
        return f"{a}pub struct {d.name}{d.gen} {{ _text: &'a str, _private: {phantom(d.gen)} }}"
    if d.body.startswith("{"):
        inner = d.body[1:-1].strip()
        if inner == "..": return f"{a}{"pub(crate) " if d.private else "pub "}struct {d.name}{d.gen}{w} {{ _private: {phantom(d.gen, is_copy(c, d))} }}"
        fields = split_top(inner)
        out = []
        for f in fields:
            if ":" not in f: out.append(f"{f.strip()}: FieldTypeNotStated")   # a field with no type: the compiler refuses it
            else: out.append(f.strip())
        return f"{a}{"pub(crate) " if d.private else "pub "}struct {d.name}{d.gen}{w} {{ {', '.join(out)} }}"
    if d.body.startswith("("):
        return f"{a}{"pub(crate) " if d.private else "pub "}struct {d.name}{d.gen}{d.body}{w};"
    if d.body == ";":   # UNIT: a unit struct, its value written by any crate
        return f"{a}{"pub(crate) " if d.private else "pub "}struct {d.name}{d.gen}{w};"
    if d.fields:
        return f"{a}{"pub(crate) " if d.private else "pub "}struct {d.name}{d.gen}{w} {{ {', '.join('pub ' + n + ': ' + t for n, t in d.fields)}, _private: {phantom(d.gen, is_copy(c, d))} }}"
    marker_vis = "pub(crate) " if any(const_result(c, item) is d for _, item in c.free) else ""
    return f"{a}{"pub(crate) " if d.private else "pub "}struct {d.name}{d.gen}{w} {{ {marker_vis}_private: {phantom(d.gen, is_copy(c, d))} }}"

def emit_enum(c, d):
    w = f" where {d.where}" if d.where else ""
    a = ((d.attrs + " ") if d.attrs else "")
    vs = []
    dflt = bool(re.search(r"#\[derive\([^)]*\bDefault\b", d.attrs))   # RECHECK-SHARED 29 Nov: a derived `Default` marks the first unit variant `#[default]`
    for v, p in d.variants:
        mark = "#[default] " if dflt and not p else ""
        if mark: dflt = False
        vs.append(f"    {mark}{v}{(' ' if p.startswith('{') else '') + p if p else ''},")
    return f"{a}{'pub(crate) ' if d.private else 'pub '}enum {d.name}{d.gen}{w} {{\n" + "\n".join(vs) + "\n}" if vs else f"{a}{'pub(crate) ' if d.private else 'pub '}enum {d.name}{d.gen}{w} {{}}"

def private_shape(c, d):
    """Type-check construction and field access together in a module-local closure."""
    if not d.private or d.kind not in ("enum", "struct"):
        return ""
    params = split_top(d.gen[1:-1]) if d.gen else []
    if any(not re.fullmatch(r"'?\w+", param) for param in params):
        return ""
    args = ["'static" if param.startswith("'") else "()" for param in params]
    owner = ("crate::" if c.flat and "fixtures" not in d.mod else "") + d.name
    concrete = owner + ("<" + ", ".join(args) + ">" if args else "")
    shapes = d.variants if d.kind == "enum" else [(None, d.body)]
    result = []
    for variant, payload in shapes:
        path = owner + ("::" + variant if variant else "")
        if payload.startswith("("):
            types = [t.removeprefix("pub ").strip() for t in split_top(payload[1:-1])]
            names = [f"v{i}" for i in range(len(types))]
            pattern = path + "(" + ", ".join(names) + ")"
        elif payload.startswith("{") and payload.strip() != "{ .. }":
            fields = [x.removeprefix("pub ").partition(":") for x in split_top(payload[1:-1])]
            if any(not colon for _, colon, _ in fields):
                continue
            names = [name.strip() for name, _, _ in fields]
            types = [ty.strip() for _, _, ty in fields]
            pattern = path + " { " + ", ".join(names) + " }"
        elif variant or payload == ";":
            names, types, pattern = [], [], path
        elif d.kind == "struct" and not d.fields and not params:
            result.append(f"const _: {owner} = {owner} {{ _private: () }};")
            continue
        else:
            continue
        inputs = ", ".join(types)
        for param, arg in zip(params, args):
            inputs = re.sub(r"(?<!\w)" + re.escape(param) + r"\b", arg, inputs)
        value = pattern
        read = " ".join("let _ = " + name + ";" for name in names)
        result.append(f"const _: fn({inputs}) = |{', '.join(names)}| {{ let checked: {concrete} = {value}; match checked {{ "
                      f"{pattern} => {{ {read} }}" + (", _ => {}" if variant and len(shapes) > 1 else "") + " } };")
    return "\n".join(result)


def emit_inherent(c, d):
    if not d.inherent and not d.inh_consts: return ""
    lines = [f"impl{gen_decl(d.gen)} {d.name}{gen_args(d.gen)} {{"]
    for name, ty, pr in d.inh_consts:
        lines.append(f"    {vis(pr)}const {name}: {ty} = {synth(c, ty)};")
    private = [m.name for m in d.inherent if getattr(m, "private", False) and not m.gen]
    for m in d.inherent:
        body = body_for(c, m.ret, d.mod)
        if m.const and m.ret == "Self" and m.name in ("literal", "from_le_bytes"):
            marker = "core::marker::PhantomData" if d.gen else "()"
            validate = 'assert!(core::str::from_utf8(_a0).is_ok()); ' if m.name == "literal" else ""
            body = f"{{ {validate}Self {{ _private: {marker} }} }}"
        if (m.const and m.name == "literal"
                and d.path == "ryo_language::connection::concepts::vocabulary::types::ParseConfigurationIdentity"
                and m.ret in ("Self", d.path + "<'static>")):
            body = ("{ let text = match core::str::from_utf8(_a0) { Ok(s) => s, "
                    'Err(_) => panic!("invalid UTF-8 literal") }; '
                    + d.name + " { _text: text, _private: core::marker::PhantomData } }")
        if private and not getattr(m, "private", False):
            uses = " ".join("let _ = Self::" + name + ";" for name in private)
            body = "{ " + uses + " " + body[1:]
            private = []
        lines.append(f"    {sig(m)} {body}")
    lines.append("}")
    if private and not d.gen:
        for name in private:
            lines.append(f"const _: fn() = || {{ let _ = {d.name}::{name}; }};")
    return "\n".join(lines)

def concrete_captures(match, gen):
    # Self is a type parameter on a trait and an alias on its concrete implementor.
    names = []
    for name in split_top(match[1]):
        if name.strip() == "Self":
            names.extend(p.removeprefix("const ") for p in gen_names(gen))
        else:
            names.append(name.strip())
    names = sorted(dict.fromkeys(names), key=lambda name: not name.startswith("'"))
    return "use<" + ", ".join(names) + ">"


def impl_method_code(c, im, m, mod):
    return f"    {sig(m, pub=False)} {body_for(c, m.ret, mod)}"

def emit_impl(c, im):
    tname = re.match(PATH_RE, im.trait).group(0).split("::")[-1] if im.trait else ""
    w = f" where {im.where}" if im.where else ""
    head = f"{'unsafe ' if getattr(im, 'unsafe', False) else ''}impl{im.gen} {im.trait + ' for ' if im.trait else ''}{im.self_ty}{w} {{"
    lines = [head]
    listed = {m.name for m in im.methods}
    for name, gen, ty in im.assoc:
        lines.append(f"    type {name}{gen} = {ty};")
    if tname in STD_METHODS or tname in ("From", "TryFrom"):
        for m in im.methods: lines.append(impl_method_code(c, im, m, im.mod))
        for s in STD_METHODS.get(tname, []):
            if tname in ("AsRef", "FromIterator"):
                s = s.format(target=im.trait.split("<", 1)[1][:-1])
            if re.search(r"\bfn (\w+)", s).group(1) not in listed: lines.append(f"    {s} {{ todo!() }}")
        if im.trait == "strum::EnumCount":
            lines.append(f"    const COUNT: usize = {len(im.self_def.variants)};")
        if tname == "From" and "from" not in listed:
            arg = re.search(r"From<(.*)>$", im.trait).group(1)
            value = "todo!()"
            identity = "ryo_language::connection::concepts::vocabulary::types::ParseConfigurationIdentity<'a>"
            if (arg, im.self_ty) == ("&'a str", identity):
                value = "Self { _text: _a0, _private: core::marker::PhantomData }"
            elif (arg, im.self_ty) == (identity, "&'a str"):
                value = "_a0._text"
            lines.append(f"    fn from(_a0: {arg}) -> Self {{ {value} }}")
        if tname == "TryFrom" and "try_from" not in listed:
            arg = re.search(r"TryFrom<(.*)>$", im.trait).group(1)
            lines.append(f"    fn try_from(_a0: {arg}) -> Result<Self, Self::Error> {{ todo!() }}")
        if tname == "Drop" and "drop" in listed:
            lines = [l.replace("fn drop(&mut self) { todo!() }", "fn drop(&mut self) {}") for l in lines]
        if tname == "Drop": lines = [l.replace("fn drop(&mut self) { todo!() }", "fn drop(&mut self) {}") for l in lines]
    else:
        td = trait_def(c, im.trait)
        for m in im.methods: lines.append(impl_method_code(c, im, m, im.mod))
        if td is not None:
            # KIT-CELLS 30 Nov: a generic trait's parameters take the impl's arguments in a copied method
            # (`impl Rows<SyntaxErrorRow> for Collect` copies `fn write(&mut self, Row)` as `fn write(&mut self, SyntaxErrorRow)`)
            params = [g.strip().split(":")[0].strip() for g in split_top(td.gen.strip()[1:-1], ",")] if td.gen and td.gen.strip().startswith("<") else []
            am = re.search(r"<(.*)>$", re.match(PATH_RE, im.trait).group(0) + im.trait[len(re.match(PATH_RE, im.trait).group(0)):])
            args = [x.strip() for x in split_top(am.group(1), ",")] if am else []
            subst = {p_: a_ for p_, a_ in zip(params, args) if re.fullmatch(r"[A-Z][A-Za-z0-9_]*", p_)}
            for m in td.methods:
                if m.name not in listed:
                    text = f"    {sig(rewrite_method(c, m), pub=False)} {body_for(c, rewrite_ret(c, m.ret), im.mod)}"
                    for p_, a_ in subst.items(): text = re.sub(rf"\b{p_}\b", a_, text)
                    lines.append(re.sub(r"use<([^<>]*)>", lambda match: concrete_captures(match, im.gen), text))
            for name, ty in td.consts:
                if name not in {n for n, *_ in im.consts}:
                    lines.append(f"    const {name}: {rewrite(c, ty)} = {synth(c, ty)};")
    lines.append("}")
    if "sealed::Sealed" in (trait_def(c, im.trait).bounds if im.trait and trait_def(c, im.trait) else ""):
        lines.append(f"impl{im.gen} crate::{sealed_path(c, im.trait)}::sealed::Sealed for {im.self_ty} {{}}")
    return "\n".join(lines)

def sealed_path(c, trait):
    d = trait_def(c, trait)
    return "::".join(d.path.split("::")[1:-1])

REEXPORT = {}   # lib -> {name: defining path}

def rewrite(c, text):
    """`ryo_x::...::Name` of a crate this one does not depend on -> a dependency's root re-export of Name"""
    deps = {d.lib for d in c.deps} | {c.lib}
    def sub(m):
        lib, rest = m.group(1), m.group(2)
        if lib in deps or lib not in REEXPORT: return m.group(0)
        name = rest.split("::")[-1]
        for d in c.deps:
            tgt = REEXPORT.get(d.lib, {}).get(name)
            if tgt and tgt.split("::")[0] == lib: return f"{d.lib}::{name}"   # the dependency re-exports that crate's name
        return m.group(0)
    return re.sub(r"\b(ryo_[a-z_]+|ryo)::((?:[a-z_][a-z0-9_]*::)*[A-Za-z_][A-Za-z0-9_]*)", sub, text)

def rewrite_method(c, m):
    return Method(m.name, rewrite(c, m.gen), [rewrite(c, p) for p in m.params], rewrite(c, m.ret), rewrite(c, m.where), m.const)

def rewrite_ret(c, r): return rewrite(c, r)

def synth(c, ty, depth=0):
    """a constant expression of type `ty` (for a `pub const`), else a panic the compiler evaluates lazily"""
    ty = ty.strip()
    if depth > 6: return "todo!()"
    if re.fullmatch(r"[ui](8|16|32|64|128|size)", ty): return "0"
    if ty in ("f32", "f64"): return "0.0"
    if ty == "bool": return "false"
    if ty == "char": return "'a'"
    if re.fullmatch(r"&('\w+ )?str", ty): return '""'
    if re.match(r"^&('\w+ )?\[", ty): return "&[]"
    m = re.fullmatch(r"\[(.*);\s*(\d+)\]", ty)
    if m: return "[" + ", ".join(synth(c, m.group(1), depth + 1) for _ in range(int(m.group(2)))) + "]"
    m = re.match(PATH_RE, ty)
    if not m: return "todo!()"
    base = m.group(0); args = ty[m.end():]
    lib = base.split("::")[0]
    owner = None
    if lib == c.lib or lib == "Self": owner = (c, resolve_owner(c, base))
    elif lib in BYLIB: owner = (BYLIB[lib], resolve_owner(BYLIB[lib], base) or reexported(lib, base))
    if owner is None or owner[1] is None:
        if base in ("Vec", "std::vec::Vec"): return "Vec::new()"
        return "todo!()"
    oc, d = owner
    if isinstance(d, tuple): oc, d = d
    if d.kind == "struct":
        for module, function in oc.free:
            if const_result(oc, function) is d and not getattr(function, "private", False):
                path = "::".join([oc.lib, *module, function.name])
                return f"{path}({constant_input(function)})"
        for ctor in d.inherent:
            if not ctor.const or ctor.ret != "Self": continue
            if ctor.name == "literal": return f'{base}::literal(b"")'
            if ctor.name == "from_le_bytes":
                for im in oc.impls:
                    raw = re.fullmatch(r"(?:core::convert::)?From<([iu](?:8|16|32|64|128|size))>", im.trait)
                    if im.self_def is d and raw:
                        return f"{base}::from_le_bytes(0_{raw[1]}.to_le_bytes())"
        if d.body.startswith("("):
            inner = split_top(d.body[1:-1])
            if all(x.startswith("pub ") for x in inner):
                return f"{base}(" + ", ".join(synth(oc, x[4:], depth + 1) for x in inner) + ")"
        if d.body.startswith("{") and d.body[1:-1].strip() != "..":
            fs = split_top(d.body[1:-1])
            if all(f.startswith("pub ") and ":" in f for f in fs):
                return f"{base} {{ " + ", ".join(f"{f[4:].split(':')[0].strip()}: {synth(oc, f.split(':', 1)[1], depth + 1)}" for f in fs) + " }"
        if d.body == ";" and not d.gen: return base   # UNIT: the unit struct's value
        if not d.body and not d.fields and oc is c and not d.gen:
            return f"{base} {{ _private: () }}"
        return "todo!()"
    if d.kind == "enum":
        for v, p in d.variants:
            if not p: return f"{base}::{v}"
        return "todo!()"
    return "todo!()"

def reexported(lib, base):
    name = base.split("::")[-1]
    tgt = REEXPORT.get(lib, {}).get(name)
    if not tgt: return None
    tl = tgt.split("::")[0]
    if tl in BYLIB:
        d = resolve_owner(BYLIB[tl], tgt)
        return (BYLIB[tl], d) if d else None
    return None

def emit_standin(c, mod, name, traits, copy):
    derives = "Clone, Copy, Debug" if copy else "Clone, Debug"
    lines = [f"#[derive({derives})]\nstruct {name};"]  # LAYOUT 29 Nov: Clone, so a stand-in meets `instrumentation::Instruments: Clone` (profile's `-> impl InstrumentsPort` factories)
    for t in traits:
        td = trait_def(c, t)
        impl_trait = t
        bindings = {}
        if "<" in t and t.endswith(">"):
            base, arguments = t.split("<", 1)
            positional = []
            for arg in split_top(arguments[:-1]):
                binding = re.fullmatch(r"(\w+)\s*=\s*(.+)", arg)
                if binding:
                    bindings[binding[1]] = binding[2]
                else:
                    positional.append(arg)
            impl_trait = base + ("<" + ", ".join(positional) + ">" if positional else "")
        lines.append(f"impl {impl_trait} for {name} {{")
        if impl_trait == "instrumentation::Instruments":
            # The adapter comes from a real package outside the generated product.
            lines.extend(["    type Start = ();",
                          "    fn enter(&self, _: instrumentation::PointName) {}",
                          "    fn leave(&self, _: (), _: &[instrumentation::MeasurementCount]) {}",
                          "    fn outcome(&self, _: instrumentation::PointName, _: instrumentation::OutcomeName) {}"])
        if td is not None:
            for an, gen, bounds, where in td.assoc:
                rhs = bindings[an] if an in bindings else assoc_standin(c, mod, bounds)
                lines.append(f"    type {an}{gen} = {rhs}{' where ' + where if where else ''};")
            for cn, ty in td.consts:
                lines.append(f"    const {cn}: {rewrite(c, ty)} = {synth(c, rewrite(c, ty))};")
            for m in td.methods:
                rm = rewrite_method(c, m)
                lines.append(f"    {sig(rm, pub=False)} {body_for(c, rm.ret, mod)}")
            # supertraits of the crate's own vocabulary
            for sup in split_top(td.bounds, "+"):
                sup = sup.strip()
                if sup == "instrumentation::Instruments" and sup not in traits:
                    traits.append(sup)
                sd = trait_def(c, sup) if sup and not sup.startswith("'") and sup not in ("Send", "Sync", "Debug") and "Sealed" not in sup else None
                if sd is not None and sup not in traits:
                    traits.append(rewrite(c, sup if "::" in sup else td.path.rsplit("::", 1)[0] + "::" + sup))
        lines.append("}")
    return "\n".join(lines)

def assoc_standin(c, mod, bounds):
    bs = [b.strip() for b in split_top(bounds, "+")] if bounds else []
    for b in bs:
        it = re.match(r"^(?:core::iter::)?Iterator<Item\s*=\s*(.*)>$", b)
        if it: return f"core::iter::Empty<{it.group(1)}>"
    for bound in bs:
        definition = trait_def(c, bound) if re.match(PATH_RE, bound) else None
        if definition is not None:
            contract = "impl " + bounds
            if "Copy" in split_top(definition.bounds, "+") and "Copy" not in bs:
                contract += " + Copy"
            return standin_value(c, contract, mod)
    return "()"

# ------------------------------------------------------------------ module tree and files
def place(c, d):
    """module path of a definition: its listed path, or for a root item the sheet's Files entry"""
    if d.mod: return d.mod
    return c.files.get(d.name, [])

def build(crates):
    for c in crates:
        c.standins = []
        c.stand_in_fn = set()
        c.modcode = collections.defaultdict(list)
        moved = []
        for d in list(c.defs.values()):
            mod = place(c, d)
            if mod != d.mod: moved.append((mod, d.name, d.private))
            d.mod = mod
            if d.kind == "trait": code = emit_trait(c, d)
            elif d.kind == "struct": code = emit_struct(c, d)
            elif d.kind == "enum": code = emit_enum(c, d)
            else: code = f"pub union {d.name} {{}}"
            c.modcode[tuple(mod)].append(rewrite(c, code))
            witness = private_shape(c, d)
            if witness:
                c.modcode[tuple(mod)].append(rewrite(c, witness))
            inh = emit_inherent(c, d)
            if inh: c.modcode[tuple(mod)].append(rewrite(c, inh))
        for im in c.impls:
            if im.self_def is not None: im.mod = im.self_def.mod
            if (c.listing, im.line) in FILEMARK: im.mod = FILEMARK[(c.listing, im.line)]
            if im.self_def is not None and im.trait.startswith("zerocopy::") and im.trait in im.self_def.attrs:
                # The derive emits the trait's sealed implementation on this locally defined type.
                continue
            code = emit_impl(c, im)
            if "fixtures" not in im.mod:
                source = re.fullmatch(r"(?:core::convert::)?From<(" + c.lib + r"::[\w:]+)>", im.trait)
                source_def = resolve_owner(c, source[1]) if source else None
                if source_def and "fixtures" in source_def.mod:
                    code = "#[cfg(test)]\n" + code
            c.modcode[tuple(im.mod)].append(rewrite(c, code))
        for mod, item in c.free:
            if isinstance(item, Method):
                body = body_for(c, item.ret, mod)
                result = const_result(c, item)
                if result is not None:
                    marker = "core::marker::PhantomData" if result.gen else "()"
                    validate = 'assert!(core::str::from_utf8(_a0).is_ok()); ' if constant_input(item) == 'b""' else ""
                    body = f"{{ {validate}{result.path} {{ _private: {marker} }} }}"
                if c.lib == "ryo_language" and mod == ["contract"] and item.const and item.name == "name":
                    body = "{ ryo_language::contract::ExpectedText::Written(_a0) }"
                if item.gen and not getattr(item, "private", False):
                    for other_mod, other in c.free:
                        if (other_mod == mod and isinstance(other, Method) and getattr(other, "private", False)
                                and other.gen == item.gen and not any("impl " in param for param in other.params)):
                            body = "{ let _ = " + other.name + "::" + gen_args(other.gen) + "; " + body[1:]
                c.modcode[tuple(mod)].append(rewrite(c, f"{sig(item)} {body}"))
                if getattr(item, "private", False) and not item.gen and not any("impl " in p for p in item.params):
                    c.modcode[tuple(mod)].append(f"const _: fn() = || {{ let _ = {item.name}; }};")
                if getattr(item, "private", False) and mod == ["cases"] and item.name == "run":
                    c.modcode[tuple(mod)].append("const _: fn() = || run::<(), (), ()>(&[], Word::Succeeds, Ok);")
            else: c.modcode[tuple(mod)].append(rewrite(c, item))
        for mod, name, ty, pr in c.consts:
            c.modcode[tuple(mod)].append(rewrite(c, f"{vis(pr)}const {name}: {ty} = {synth(c, ty)};"))
        i = 0
        while i < len(c.standins):
            mod, name, traits, copy = c.standins[i]
            c.modcode[tuple(mod)].append(rewrite(c, emit_standin(c, mod, name, traits, copy)))
            i += 1
        for mod in c.stand_in_fn:
            c.modcode[mod].append("fn stand_in<T>() -> T { todo!() }")
        for name, pr, mmod in c.macros:
            if c.lib == "ryo_relations" and name in schemas.declarations():
                body = schemas.item_macro(name)
            elif c.lib == "ryo_relations" and name == "each_relation":
                body = schemas.catalog_macro()
            elif c.lib == "ryo_relations" and name == "relation_names":
                body = schemas.macro(schemas.source("catalog/service.rs"), name)
            elif c.lib == "ryo_language":
                body = language_macro(name)
            elif pr:
                source = "catalog/types.rs" if name == "relation_row" else "catalog/service.rs"
                body = schemas.macro(schemas.source(source), name)
                if name == "relation_row":
                    body = body.replace("Filled ( $( $key )* ))", "Filled ( $( $key )* ) $size)")
                    body = body.replace("Filled ($shape:ident ($key:ident))) =>", "Filled ($shape:ident ($key:ident)) $size:ident) =>")
                    body = body.replace("Filled (Whole)) =>", "Filled (Whole) $size:ident) =>")
                    body = body.replace("$crate::domain::relations::types::FactForm::Filled("
                                        "$crate::domain::relations::types::FilledKey::Whole)",
                                        "$crate::FactForm::Filled { key: $crate::FilledKey::Whole, size: $crate::RelationSize::$size }")
                    body += "\nconst _: crate::FactForm = relation_row!(@form BindingEvent BindingEventColumn Filled (Whole) PerElement);"
                if name == "kept_relations":
                    body = body.replace("$crate::kept_relations!", "kept_relations!")
                if name == "optional_relations":
                    body = body.replace("$crate::kept_relations!", "kept_relations!")
                    body += ("\nmacro_rules! assert_optional { (syntax { BindingEvent binding_event BindingEventRow "
                             "BindingEventColumn; }) => { const _: () = (); }; }"
                             "\noptional_relations!(assert_optional; syntax { BindingEvent binding_event "
                             "BindingEventRow BindingEventColumn optional; });")
            else:
                raise ValueError(f"{c.lib}: no declaration for macro {name}")
            c.modcode[mmod].append(("" if pr or "fixtures" in mmod else "#[macro_export]") + "\n" + body)
        # root re-exports: listed ones, then the flat items placed in a module by the Files paragraph
        seen = set()
        for ui, (mod, target, alias) in enumerate(c.uses):
            t = target.rstrip("!")
            if t.split("::")[0] == c.lib: t = "crate::" + t.split("::", 1)[1]
            nm = alias or t.split("::")[-1]
            key = (tuple(mod), nm)
            if key in seen: continue
            seen.add(key)
            use = "pub(crate) use" if ui in c.priv_uses else "pub use"
            c.modcode[tuple(mod)].append(f"{use} {t}{' as ' + alias if alias else ''};")
        if c.flat:   # the header's "src/lib.rs re-exports every item flat"
            for d in c.defs.values():
                if d.mod and ((), d.name) not in seen:
                    # a private item keeps its in-crate root name, unexported (SURFACE 28 Nov)
                    use = "pub(crate) use" if d.private else "pub use"
                    seen.add(((), d.name)); c.modcode[()].append(f"{use} crate::{'::'.join(d.mod)}::{d.name};")
            for mod, name, ty, pr in c.consts:
                if mod and ((), name) not in seen:
                    use = "pub(crate) use" if pr else "pub use"
                    seen.add(((), name)); c.modcode[()].append(f"{use} crate::{'::'.join(mod)}::{name};")
        for mod, name, ty, pr in c.consts:
            if pr:
                ref = name if ((), name) in seen else "::".join(["crate", *mod, name])
                c.modcode[()].append(f"const _: {ty} = {ref};")
        for mod, name, pr in moved:
            if ((), name) not in seen and mod:
                seen.add(((), name))
                use = "pub(crate) use" if pr else "pub use"
                c.modcode[()].append(f"{use} crate::{'::'.join(mod)}::{name};")

def language_macro(name):
    base = "crates/ryo/crates/sdk/src/resources/languages/macros/"
    if name == "link":
        return """macro_rules! link {
    ($name:expr, walk: $walk:expr, project: $project:expr, instruments: $kit:expr $(,)?) => {{
        let kit = $kit;
        $crate::NumberedWalk::new($walk, kit.clone()).map(|walk| $crate::LanguageConnection::new(
            $crate::LanguageName::from(($name).to_string()), $crate::LanguageBuild::from(env!("CARGO_PKG_VERSION").to_string()),
            walk, $crate::LinkedProject::new($project, kit)))
    }};
    ($name:expr, walk: $walk:expr, project: $project:expr, instruments: $kit:expr, registration: $registration:expr $(,)?) => {{
        let kit = $kit;
        $crate::NumberedWalk::new($walk, kit.clone()).map(|walk| $crate::LanguageRegistration::register(
            $registration, $crate::LanguageName::from(($name).to_string()),
            $crate::LanguageBuild::from(env!("CARGO_PKG_VERSION").to_string()),
            walk, $crate::LinkedProject::new($project, kit)))
    }};
}"""
    if name == "kinds":
        body = schemas.macro(schemas.source("kinds/service.rs"), name)
        return body.replace("domain::relations::types::", "").replace("domain::terms::types::", "")
    if name == "selects":
        return schemas.macro(schemas.pinned("crates/ryo/crates/language/src/cases.rs"), name)
    body = schemas.macro(schemas.pinned(base + name + ".rs"), name)
    if name == "reads":
        start = body.index("    (\n        $item:ident => $relation:ty, manifests")
        body = "macro_rules! reads {\n" + body[start:]
        helpers = schemas.pinned(base + "statements.rs")
        for helper in ("__reads_statements", "__reads_value"):
            arms = schemas.macro(helpers, helper).partition("{")[2].rsplit("}", 1)[0]
            arms = re.sub(r"^    \(", "    (@" + helper + " ", arms, flags=re.M)
            body = body.rstrip()[:-1] + arms + "}"
        for helper in ("__reads_statements", "__reads_value"):
            body = body.replace("$crate::" + helper + "!(", "$crate::reads!(@" + helper + " ")
    body = body.replace("$crate::languages::", "$crate::").replace("$crate::CatalogRelation", "$crate::RelationsItem")
    if name == "fills":
        body = body.replace("$crate::FileWords", "$crate::Dictionary").replace("&mut dyn $crate::Rows", "&mut impl $crate::Rows")
    return body


def dep_line(d):
    """D8: dependencies expose their normal surface, including in the composition probe."""
    return f'{d.pkg} = {{ path = "../{d.pkg}" }}'


# Type-check the CLI's private rendering and query boundaries using its actual argument types.
CLI_PRIVATE = r"""
const _: fn() = || {
    use crate::{outcome::{Outcome, remedy::Remedy}, output::{self, render::interface::Render}};
    use std::io::Write;
    struct Answer;
    impl std::fmt::Display for Answer {
        fn fmt(&self, _: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { todo!() }
    }
    impl output::Encoded for Answer {
        fn json(&self, _: &mut dyn Write, _: output::Spacing) -> std::io::Result<()> { todo!() }
    }
    let _ = |render: &dyn Render, error: &tracing::subscriber::SetGlobalDefaultError, writer: Box<dyn Write + Send>| {
        let _ = error.next();
        let _ = output::fail(render, error, Outcome::Error);
        let _ = output::present(render, &Answer, Outcome::Success);
        let _ = output::Encoded::json(&Answer, &mut std::io::sink(), output::Spacing::Compact);
        let _ = output::stream(render, Outcome::Success, |_| {});
        let _ = output::written(render, writer, |_| Ok::<(), ()>(()), |_| ());
        let _ = output::progress::layer::<tracing_subscriber::Registry>(render);
        let _ = render.answer(&Answer);
        let _ = render.document();
        render.settle();
        let _ = render.write_with(Box::new(|_| {}));
        let _ = render.progress_shown();
    };
    let _ = crate::resources::query::run::<instrumentation::Off>;
    let _ = crate::resources::query::run::command::run::<instrumentation::Off>;
    let _ = crate::resources::query::validate::command::run::<instrumentation::Off>;
};
"""


def write(crates):
    os.makedirs(OUT, exist_ok=True)
    members = []
    for c in crates:
        cdir = os.path.join(OUT, c.pkg); members.append(c.pkg)
        os.makedirs(os.path.join(cdir, "src"))
        fit = fit_text(c)
        deps = [dep_line(d) for d in c.deps]
        deps += [f"{e} = {EXTERNAL[e]}" for e in sorted(c.external)]
        # The project fit imports a sibling Rust module. Cargo must run fit.rs as its only target.
        project_fit = 'autotests = false\n\n[[test]]\nname = "fit"\npath = "tests/fit.rs"\n' if c.folder == "application/project" else ""
        open(os.path.join(cdir, "Cargo.toml"), "w").write(
            f'[package]\nname = "{c.pkg}"\nversion = "0.0.0"\nedition = "2024"\npublish = false\n{project_fit}\n[lib]\nname = "{c.lib}"\npath = "src/lib.rs"\n\n[dependencies]\n' + "\n".join(deps) + "\n")
        mods = set(c.modcode) | set(c.mods)
        allmods = set()
        for m in mods:
            for k in range(len(m) + 1): allmods.add(tuple(m[:k]))
        for m in sorted(allmods):
            kids = sorted({x[len(m)] for x in allmods if len(x) == len(m) + 1 and x[:len(m)] == m})
            text = []
            if m == ():
                text.append(f"//! {c.pkg}: a stub transcription of {c.folder}/api.txt (bead ryo-fmx3.1.13.23.4.110); throwaway.")
                text.append(f"extern crate self as {c.lib};")
                if c.lib == "ryo_cli":
                    text.append(CLI_PRIVATE)
            text.extend("#[cfg(test)] mod fixtures;" if k == "fixtures" else f"pub mod {k};" for k in kids)
            if m == () and c.lib == "ryo":
                text.append("#[cfg(test)]\nmod composition_test;")
                open(os.path.join(cdir, "src", "composition_test.rs"), "w").write(COMPOSITION)
            for item in c.modcode.get(m, []):
                if "fixtures" not in m and re.match(r"pub(?:\(crate\))? use crate::(?:\w+::)*fixtures\b", item):
                    item = "#[cfg(test)] " + re.sub(r"^pub(?:\(crate\))?", "pub(crate)", item)
                text.append(item)
            path = os.path.join(cdir, "src", *m[:-1], (m[-1] + ".rs") if m else "lib.rs")
            os.makedirs(os.path.dirname(path), exist_ok=True)
            open(path, "w").write("\n".join(text) + "\n")
        write_fit(c, cdir, fit)
        if c.folder == "application/project" and re.search(r"^mod worker_transfer;", fit, re.M):
            shutil.copyfile(Path(ROOT, c.folder, "tests/worker_transfer.rs"), Path(cdir, "tests/worker_transfer.rs"))
    members.append(write_probe(crates))
    open(os.path.join(OUT, "Cargo.toml"), "w").write(
        '[workspace]\nresolver = "3"\nmembers = [\n' + "".join(f'    "{m}",\n' for m in members) + "]\n")
    if LOCK: shutil.copy(LOCK, os.path.join(OUT, "Cargo.lock"))


def fit_text(c, contracts=ROOT):
    """the required Cargo integration test source from the owning dossier"""
    source = Path(contracts, c.folder, "tests", "fit.rs")
    if not source.is_file():
        sys.exit(f"missing required fit probe: {source}")
    body = source.read_text()
    if not body.strip():
        sys.exit(f"empty fit probe: {source}")
    if re.search(r"#!?\[\s*(allow|expect)\b", body):
        sys.exit(f"{source}: a probe writes no #[allow]")
    return body

def write_fit(c, cdir, body):
    """Emit the dossier's fit probe as a Cargo integration test. Its public interface consists of
    the top-level declarations witnessing the package's public contract."""
    head = [f"//! {c.pkg}: {c.folder}/tests/fit.rs, the crate's compile probes against its stub (never run); throwaway.",
            ]
    body = re.sub(r"^(fn|const fn|struct|enum|type|trait|const|mod) (?!_\b)", r"pub \1 ", body, flags=re.M)
    if c.folder == "languages":
        head.append(f"extern crate {c.lib} as lang;")
        fixtures = {"ryo_python": "python_fixture_probes!();", "ryo_typescript": "project_fixture_probe!(npm);",
                    "ryo_rust": "project_fixture_probe!(project);"}
        if c.lib in fixtures:
            body += "\n" + fixtures[c.lib] + "\n"
    os.makedirs(os.path.join(cdir, "tests"), exist_ok=True)
    open(os.path.join(cdir, "tests", "fit.rs"), "w").write("\n".join(head) + "\n" + body)

def write_probe(crates):
    """the composition probe of the data-flow proof (bead ryo-fmx3.1.13.23.4.132): checks/dataflow_paths.py's PROBE as the crate
    `idiomatic-sh-ryo-probe`, depending on every crate, so the three paths type-check end to end; generated, never hand-kept"""
    import importlib.util
    spec = importlib.util.spec_from_file_location("dataflow_paths", os.path.join(os.path.dirname(os.path.abspath(__file__)), "dataflow_paths.py"))
    paths = importlib.util.module_from_spec(spec); spec.loader.exec_module(paths)
    pkg = "idiomatic-sh-ryo-probe"
    os.makedirs(os.path.join(OUT, pkg, "src"))
    composition, marker, sdk = paths.PROBE.partition("// ---------------------------------------------------------------- path (c):")
    if not marker:
        raise ValueError("missing SDK consumer probe")
    sdk = "use std::sync::Arc;\n" + next(line for line in composition.splitlines() if line.startswith("pub fn got<")) + "\n" + "//" + sdk
    directory = Path(OUT, pkg)
    manifest = (f'[package]\nname = "{pkg}"\nversion = "0.0.0"\nedition = "2024"\npublish = false\n'
                '[lib]\nname = "ryo_probe"\n[dependencies]\n')
    manifest += dep_line(next(c for c in crates if c.lib == "ryo")) + "\n[dev-dependencies]\n"
    deps = [dep_line(c) for c in crates if c.lib != "ryo"] + [f"rayon = {EXTERNAL['rayon']}", f"instrumentation = {EXTERNAL['instrumentation']}"]
    (directory / "Cargo.toml").write_text(manifest + "\n".join(deps) + "\n")
    (directory / "src/lib.rs").write_text(sdk)
    (directory / "tests").mkdir()
    (directory / "tests/composition.rs").write_text(composition)
    return pkg

# The SDK's composition (edges/sdk sheet 5a, `Linter::new`), as a type-level probe in the SDK stub's test target: each
# use case and service wired from the listings' types, each bound the composing call needs asserted. Bodies are never run.
from runpy import run_path

COMPOSITION = """//! The SDK's composition (sheet 5a) as types: each bound `Linter::new` and the query/validate calls need, asserted.
//! DI 28 Nov (bead .114, PATTERN.md rule 3): the store factory (`ryo_store::Stores`) goes in at `new` (scan, cross-file);
//! the scan and lint use cases take one environment each (form B), named here, at the edge, as the SDK names them.
//! SURFACE 28 Nov (bead .115, PATTERN.md section 7): the parser, the checker, the lowering and the load service hold other
//! crates' services, so each takes one environment (form B); the edge names the four marker types below.
/// The test kit exercises generic composition without a measuring dependency in the probe.
#[derive(Clone)]
pub struct Kit;
impl instrumentation::Instruments for Kit {
    type Start = ();
    fn enter(&self, _: instrumentation::PointName) {}
    fn leave(&self, _: (), _: &[instrumentation::MeasurementCount]) {}
    fn outcome(&self, _: instrumentation::PointName, _: instrumentation::OutcomeName) {}
}
fn kit() -> Kit { Kit }
type Ops = ryo_operators::operator_catalog::service::OperatorCatalogService<Kit>;
type Cmp = ryo_operators::compare::service::CompareService<Kit>;
type Kn = ryo_operators::kernels::service::KernelsService<Cmp, Kit>;
type Prep = ryo_operators::prepare::service::PrepareService<Kn, Kit>;
type RunS = ryo_operators::run::service::RunService<Kn, ryo_operators::stops::service::StopsService<Kit>, Kit>;
struct SynEnv;
impl ryo_ryoql::syntax::service::SyntaxEnv for SynEnv { type Instruments = Kit; }
type Syn = ryo_ryoql::syntax::service::SyntaxService<SynEnv>;
struct LwEnv;
impl ryo_plan::lower::service::LowerEnv for LwEnv {
    type Compare = Cmp;
    type Description = ryo_relations::DescriptionService;
    type Terms = ryo_relations::TermsService;
    type Catalog = ryo_relations::CatalogService;
    type Operators = Ops;
    type Passes = ryo_plan::passes::service::PassesService<Kit>;
    type Partition = ryo_plan::partition::service::PartitionService<Kit>;
    type Instruments = Kit;
}
type Lw = ryo_plan::lower::service::LowerService<LwEnv>;
struct LdEnv;
impl ryo_programs::load::service::LoadEnv for LdEnv {
    type Terms = ryo_relations::TermsService;
    type Parse = ryo_ryoql::parse::service::ParseService<Syn, Kit>;
    type Lower = Lw;
    type Prepare = Prep;
    type Instruments = Kit;
}
type Ld = ryo_programs::load::service::LoadService<LdEnv>;
struct BdEnv;
impl ryo_programs::bind::service::BindEnv for BdEnv { type Lower = Lw; type Catalog = ryo_relations::CatalogService; type Prepare = Prep; type Instruments = Kit; }
type Bd = ryo_programs::bind::service::BindService<BdEnv>;
struct CkEnv;
impl ryo_ryoql::check::service::CheckEnv for CkEnv { type Syntax = Syn; type Catalog = ryo_relations::CatalogService; type Operators = Ops; type Instruments = Kit; }
type Ck = ryo_ryoql::check::service::CheckService<CkEnv>;
/// RECHECK-SHARED 29 Nov (N52): the store takes its column pool and the kit through `new`
type Pool = ryo_store::ColumnPoolService<Kit>;
type Stores = ryo_store::Stores<Pool, Kit>;
type Store = ryo_store::Store<Pool, Kit>;
type Screen = ryo_screen::inbound::use_cases::screen::use_case::ScreenUseCaseImpl<ryo_screen::domain::clauses::service::ClausesService<Kit>, ryo_screen::domain::witness_run::service::WitnessRunService<Kit>, Kit>;
pub struct PassEnv;
impl ryo_execute::domain::screening_pass::service::ScreeningPassEnv for PassEnv {
    type Screen = Screen;
    type Instruments = Kit;
}
pub struct PrepareEnv;
impl ryo_screen::inbound::use_cases::prepare_screens::use_case::PrepareScreensEnv for PrepareEnv {
    type Price = ryo_screen::domain::price::service::PriceService<Kit>;
    type Compare = Cmp;
    type Catalog = ryo_relations::CatalogService;
    type Description = ryo_relations::DescriptionService;
    type Instruments = Kit;
}
type Prices = ryo_screen::inbound::use_cases::prepare_screens::use_case::PrepareScreensUseCaseImpl<PrepareEnv>;
""" + run_path(str(Path(__file__).with_name("dataflow_paths.py")))["registration_probe"]() + """
struct ScanEnv;
impl ryo_execute::inbound::use_cases::scan::use_case::ScanEnv for ScanEnv {
    type Openers = registration::Entries<Self>;
    type Stores = Stores;
    type Terms = ryo_relations::TermsService;
    type Catalog = ryo_relations::CatalogService;
    type ScreeningPass = ryo_execute::domain::screening_pass::service::ScreeningPassService<PassEnv>;
    type Run = RunS;
    type Bind = Bd;
    type PrepareScreens = Prices;
    type Locate = ryo_tree::LocateService<Kit>;  // RECHECK-SHARED 29 Nov: N49: `Locate` is crossed per file, so its service takes the kit
    type Instruments = Kit;
}
type Ex = ryo_execute::inbound::use_cases::scan::use_case::ScanUseCaseImpl<ScanEnv>;
type Rv = ryo_cross_file::inbound::use_cases::receive::use_case::ReceiveUseCaseImpl<Kit>;
struct CfEnv;
impl ryo_cross_file::inbound::use_cases::cross_file::use_case::CrossFileEnv for CfEnv {
    type Stores = Stores;
    type Run = RunS;
    type Locate = ryo_tree::LocateService<Kit>;  // RECHECK-SHARED 29 Nov: N49: `Locate` is crossed per file, so its service takes the kit
    type Spread = ryo_cross_file::domain::spread::service::SpreadService<Kit>;
    type Budget = ryo_cross_file::domain::budget::service::UnboundedBudget<Kit>;  // FLAGS 29 Nov: F6
    type Instruments = Kit;
}
type Cf = ryo_cross_file::inbound::use_cases::cross_file::use_case::CrossFileUseCaseImpl<CfEnv>;
/// An empty repository for the disk and given-corpus slots in this composition.
struct EmptyCorpus;
impl ryo_corpus::outbound::corpus::interface::CorpusPort for EmptyCorpus {
    fn inventory(&self, listing: ryo_corpus::CorpusListing) -> Result<ryo_corpus::CorpusInventory, ryo_corpus::CorpusError> {
        Ok(match listing {
            ryo_corpus::CorpusListing::Walked => ryo_corpus::CorpusInventory::Walked(Vec::new()),
            ryo_corpus::CorpusListing::Listed(paths) => ryo_corpus::CorpusInventory::Listed { paths, overlay: Vec::new() },
        })
    }
    fn observe_entry(&self, _: &std::path::Path) -> ryo_language::ObservedEntryState {
        ryo_language::ObservedEntryState::Missing
    }
    fn observed(&self, _: impl FnMut(&std::path::Path, ryo_language::ObservedEntryState)) {}
    fn missing_contribution(&self, _: &ryo_language::RootPath, _: &ryo_language::FilePath) -> ryo_corpus::InputReadFailure {
        "missing".to_owned().into()
    }
    fn read(&self, entry: ryo_corpus::CorpusEntry<'_>) -> Result<ryo_corpus::FileVersion, ryo_corpus::CorpusError> {
        let path = match entry {
            ryo_corpus::CorpusEntry::Listed(path) => path,
            ryo_corpus::CorpusEntry::Stamped(entry) => &entry.path,
        };
        Err(ryo_corpus::CorpusError::Missing { path: path.clone(), reason: "missing".to_owned().into() })
    }
    fn root(&self) -> ryo_corpus::RootState { ryo_corpus::RootState::Usable }
    fn stat(&self, _: &ryo_language::FilePath) -> Result<ryo_corpus::PathStat, ryo_corpus::CorpusError> {
        Ok(ryo_corpus::PathStat::Missing)
    }
    fn executable(&self, _: &ryo_language::FilePath) -> Result<ryo_corpus::ExecutablePermission, ryo_corpus::InputReadFailure> {
        Err("missing".to_owned().into())
    }
}
struct LintEnv;
impl ryo_lint::inbound::use_cases::lint::use_case::LintEnv for LintEnv {
    type Compiled = ryo_lint::PathGlobs;
    type DiskCorpus = EmptyCorpus;
    type GivenCorpus = Self::DiskCorpus;
    type Scan = Ex;
    type Receive = Rv;
    type CrossFile = Cf;
    type Spread = ryo_scheduler::inbound::use_cases::spread::use_case::SpreadUseCaseImpl<Kit>;
    type Instruments = Kit;
}
type Lint = ryo_lint::inbound::use_cases::lint::use_case::LintUseCaseImpl<LintEnv>;
fn lint<T: ryo_lint::inbound::use_cases::lint::interface::LintUseCase>() {}
fn load<T: ryo_programs::Load + 'static>() {}
fn lower<T: ryo_plan::Lower + 'static>() {}
fn check<T: ryo_ryoql::Check + 'static>() {}
fn scan<T: ryo_execute::inbound::use_cases::scan::interface::ScanUseCase<Store = Store>>() {}
fn tables<T: ryo_table::Tables>() {}
fn factory<T: ryo_table::StoreFactory<Store = Store> + Clone + Send + Sync>() {}
fn operators<T: ryo_operators::OperatorCatalog + Send + Sync + 'static>() {}
fn shared<T: Send + Sync>() {}
fn instruments<T: instrumentation::Instruments>() {}
fn lower_service() -> Lw {
    Lw::new(Cmp::new(kit()), Default::default(), Default::default(), Default::default(), Ops::new(kit()),
            ryo_plan::passes::service::PassesService::new(kit()), ryo_plan::partition::service::PartitionService::new(kit()), kit())
}
fn kernels() -> Kn { Kn::new(Cmp::new(kit()), kit()) }
// the edge's wiring: the factory handed to the two use cases that open worker stores, at `new`
fn wire(bundle: registration::RegisteredProviders<ScanEnv>,
        scheduler: std::sync::Arc<dyn ryo_scheduler::SchedulerPort>, closed_workers: ryo_scheduler::WorkerCount) -> (Ex, Cf) {
    let languages = std::sync::Arc::new(ryo_language::connection::concepts::language_port::service::linked(bundle.metadata, kit()));
    let stores = Stores::new(Pool::new(kit()), kit());
    let screen = Screen::new(ryo_screen::domain::clauses::service::ClausesService::new(kit()), ryo_screen::domain::witness_run::service::WitnessRunService::new(kit()), kit());
    let scan = Ex::new(ryo_execute::domain::screening_pass::service::ScreeningPassService::<PassEnv>::new(screen, kit()),
                       RunS::new(kernels(), ryo_operators::stops::service::StopsService::new(kit()), kit()), stores.clone(),
                       Bd::new(lower_service(), Prep::new(Kn::new(Cmp::new(kit()), kit()), kit()), ryo_relations::CatalogService::default(), kit()),
                       Prices::new(ryo_screen::domain::price::service::PriceService::new(kit()), Cmp::new(kit()), Default::default(), Default::default(), kit()),
                       ryo_tree::LocateService::new(kit()), Default::default(), Default::default(), bundle.entries, kit());
    let cross_file = Cf::new(languages, stores, RunS::new(kernels(), ryo_operators::stops::service::StopsService::new(kit()), kit()),
                             ryo_tree::LocateService::new(kit()),
                             ryo_cross_file::domain::spread::service::SpreadService::new(scheduler, closed_workers, kit()), ryo_cross_file::domain::budget::service::UnboundedBudget::new(kit()), kit());
    (scan, cross_file)
}
// lint's per-worker and per-file calls, as its use case makes them: open the worker's scratch from the injected factory,
// scan with project's hand-over as the sink, then receive into the same scratch; after the last file the cross-file run
fn per_worker(ex: &Ex, inputs: ryo_execute::ScanInputs<'_>, share: ryo_table::WorkerShare) {
    use ryo_execute::inbound::use_cases::scan::interface::ScanWorkers as _;
    let shared = ex.share(inputs);
    let scratch: ryo_execute::ScanScratch<'_, Store, ryo_tree::LocateService<Kit>> = ex.open(&shared, share, ryo_execute::JobRules(&[]));
    scratch.close();
}
fn per_file<'s>(ex: &'s Ex, rv: &Rv, files: Vec<ryo_execute::ScanFile<'_>>, scratch: &mut ryo_execute::ScanScratch<'s, Store, ryo_tree::LocateService<Kit>>,
            answers: &mut ryo_execute::FileAnswers<Store>, handover: &mut ryo_cross_file::Handover<Store>, record: fn(ryo_execute::ScanCounters), report: fn(ryo_execute::ScanError)) {
    use ryo_execute::inbound::use_cases::scan::interface::ScanUseCase as _;
    use ryo_cross_file::inbound::use_cases::receive::interface::ReceiveUseCase as _;
    for file in files {
        let mut sink = handover.file();
        let result = ex.scan(file, scratch, answers, &mut sink);
        record(result.counters);
        if let Err(error) = result.status { report(error); }
    }
    rv.receive(handover);
}
fn cross(cf: &Cf, run: ryo_cross_file::CrossFileRun<'_>, handovers: ryo_cross_file::Handovers<Store>, closed: &mut ryo_cross_file::ClosedPopulations<<Store as ryo_table::PackTables>::Packed>) {
    use ryo_cross_file::inbound::use_cases::cross_file::interface::CrossFileUseCase as _;
    let _answers = cf.cross_file(run, handovers, closed);
}
#[test]
fn the_composition_type_checks() {
    let _wire: fn(registration::RegisteredProviders<ScanEnv>, std::sync::Arc<dyn ryo_scheduler::SchedulerPort>, ryo_scheduler::WorkerCount) -> (Ex, Cf) = wire;
    let _per_worker: fn(&Ex, ryo_execute::ScanInputs<'_>, ryo_table::WorkerShare) = per_worker;
    let _per_file: for<'s> fn(&'s Ex, &Rv, Vec<ryo_execute::ScanFile<'_>>, &mut ryo_execute::ScanScratch<'s, Store, ryo_tree::LocateService<Kit>>, &mut ryo_execute::FileAnswers<Store>, &mut ryo_cross_file::Handover<Store>, fn(ryo_execute::ScanCounters), fn(ryo_execute::ScanError)) = per_file;
    let _cross: fn(&Cf, ryo_cross_file::CrossFileRun<'_>, ryo_cross_file::Handovers<Store>, &mut ryo_cross_file::ClosedPopulations<<Store as ryo_table::PackTables>::Packed>) = cross;
    lint::<Lint>();
    load::<Ld>();
    lower::<Lw>();
    check::<Ck>();
    scan::<Ex>();
    tables::<Store>();
    factory::<Stores>();
    operators::<Ops>();
    shared::<Lint>();
    shared::<Ex>();
    shared::<Cf>();
    instruments::<Kit>();
    fn check_validate<L: ryo_language::LanguagePort + 'static>(language: std::sync::Arc<L>) {
        let syntax = Syn::new(kit());
        let check = Ck::new(syntax, Default::default(), Ops::new(kit()), kit());
        let ports = ryo_validate::inbound::use_cases::validate::use_case::ValidatePorts {
            check: ryo_validate::outbound::check::factory::ryoql(check, kit()),
            judge: ryo_validate::outbound::judge::factory::plan(lower_service(), kit()),
            language, instruments: kit(),
        };
        fn verify(_: impl ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase) {}
        verify(ryo_validate::inbound::use_cases::validate::use_case::ValidateUseCaseImpl::new(ports));
    }
    fn load_groups(service: Ld, groups: &[ryo_programs::LoadRequest<'_>]) -> Vec<ryo_programs::LoadedRules> {
        use ryo_lint::LoadPort as _;
        let port = ryo_lint::outbound::load::factory::programs(service, kit());
        port.load(ryo_lint::LoadGroups { groups })
    }
    let _load_port = load_groups;
    check_validate(std::sync::Arc::new(ryo_language::connection::concepts::language_port::service::linked(Default::default(), kit())));
    let _check_port = ryo_validate::outbound::check::factory::ryoql::<Ck, Kit>;
    let _judge_port = ryo_validate::outbound::judge::factory::plan::<Lw, Kit>;
    let _new = Lint::new;
    let _cache_port: std::sync::Arc<dyn ryo_cache::outbound::cache::interface::CachePort> = std::sync::Arc::new(ryo_cache::outbound::cache::factory::memory(kit()));
    let _globs_port = ryo_lint::outbound::path_globs::factory::globset(kit());
    let _corpus_port = |files: Vec<ryo_corpus::CorpusFile>, given: ryo_language::GivenProjectInventory|
        { ryo_corpus::outbound::corpus::factory::memory(files, given, kit()) };
    let _wired: (Ld, Lw) = (
        Ld::new(ryo_ryoql::parse::service::ParseService::new(Syn::new(kit()), kit()), lower_service(), Prep::new(Kn::new(Cmp::new(kit()), kit()), kit()), Default::default(), kit()),
        lower_service());
}
"""

BYLIB = {}
def main():
    global BYLIB
    crates, bylib = load()
    BYLIB = bylib
    for c in crates:
        c._last_enum = None
        first_pass(c)
    for c in crates:
        for d in c.defs.values():
            if d.kind == "trait": TRAITS[(c.lib, d.name)] = d
    for c in crates:
        second_pass(c, bylib)
    for c in crates:
        if c.lib == "ryo_relations":
            # the collection pattern (item.rs: `impl RelationsItem for <Relation>`), instantiated for the samples
            for mod, item in RELATIONS:
                base = f"ryo_relations::catalog::collections::relations::{mod}::item::"
                # the column enum's Clone and Copy are listed impls now (CONSIST 28 Nov), not a derive written here
                im = Impl(c, "", "ryo_relations::RelationsItem", base + item, "", 0)
                im.self_def = c.defs.get(base + item)
                im.assoc = [("Column", "", base + item + "Column"), ("Row", "", base + item + "Row"),
                            ("Words", "", f"[ryo_table::CellWord; {len(schemas.columns(mod))}]")]
                c.impls.append(im)
    for c in crates:
        REEXPORT[c.lib] = {}
        for ui, (mod, target, alias) in enumerate(c.uses):
            if ui in c.priv_uses: continue
            if not mod: REEXPORT[c.lib][(alias or target.rstrip("!").split("::")[-1])] = target.rstrip("!")
        for d in c.defs.values():
            REEXPORT[c.lib].setdefault(d.name, d.path)
    build(crates)
    global OUT
    dest = Path(OUT).resolve()
    inputs = [Path(ROOT).resolve(), Path(schemas.REPO).resolve()]
    if any(dest == p or dest in p.parents or p in dest.parents for p in inputs):
        sys.exit(f"unsafe output directory {dest}")
    if dest.exists() and (not dest.is_dir() or any(dest.iterdir())):
        sys.exit(f"output must be fresh or empty: {dest}")
    if LOCK:
        try:
            with open(LOCK, "rb") as source:
                if not tomllib.load(source).get("package"):
                    raise ValueError("no locked packages")
        except (OSError, ValueError) as error:
            sys.exit(f"invalid STUB_LOCK: {error}")
    dest.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=dest.parent) as temporary:
        OUT = str(Path(temporary) / "out")
        write(crates)
        for target in Path(OUT).rglob("*.rs"):
            if re.search(r"^\s*#!?\[\s*(?:allow|expect)\b", target.read_text(), re.M):
                sys.exit(f"{target.relative_to(OUT)}: generated target contains a lint suppression")
        os.replace(OUT, dest)
    OUT = str(dest)
    for u in UNSTATED: print("unstated: " + u, file=sys.stderr)
    print(f"stub-workspace: {len(crates)} crates, {sum(len(c.defs) for c in crates)} definitions, "
          f"{sum(len(c.impls) for c in crates)} impls -> {OUT}", file=sys.stderr)

if __name__ == "__main__":
    main()
