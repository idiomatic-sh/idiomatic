#!/usr/bin/env python3
"""listing-diff.py LIBRARY BUILT [CONTRACTS_DIR]: compares a built crate's public API with its drafted api.txt and prints
every item in one and not the other (bead ryo-fmx3.1.13.23.4.111 step 3). Exit 0 and no output when they agree.

LIBRARY is the crate's library name as its listing's header gives it (`ryo_table`, `ryo` for the SDK, `ryo_cli` for the
command line, `ryo_python` .. for the nine languages). For benchmarks use `benchmark`, `benchmark_contracts`,
`profile_tools` or `ryo_lint_images`. These sections carry forward the exported declarations of their pinned move rows.
The benchmark comparison uses rust-analyzer to parse those Rust declarations, including their module paths.
BUILT is either
- rustdoc JSON of the built crate (`.json`; nightly `rustdoc -Z unstable-options --output-format json`, which is what
  `cargo public-api` reads), or
- the text `cargo public-api -p <package> -sss` prints. From the crate workspace the checker verifies
  this text against the rustdoc JSON the command produced in target/doc. For archived output, place the matching
  <library>.json beside the text. The display alone flattens re-exports and cannot identify their targets.

The listing side is read with checks/stub-workspace.py's own parser (its notations: `{ pub a: T }` field groups,
`::{A, B}` variant groups, grouped impls, the collection templates instantiated with the pinned active relations), so the two
sides are compared as the stub workspace transcribes the listing. Lines under `# NO LONGER PUBLIC`, lines a listing marks
dropped (`  -- `) and every tag (`  [..]`) are ignored.

Both sides compare qualified definitions, their members and exported paths. Type spellings retain qualification,
generic arguments and lifetimes.
- unlisted derive-generated impls are not compared (RECHECK-SHARED 29 Nov, REVIEW-CHECKLIST A7): a type's derives
  are written once, `[derives: ..]` on its own line. The text form (`-sss`) drops them, and in rustdoc JSON an impl whose
  `attrs` hold `#[automatically_derived]` is included only when the listing explicitly requires its exact signature; on the listing side an `impl` line of a derivable std trait (`Clone`,
  `Copy`, `Debug`, `Default`, `PartialEq`, `Eq`, `PartialOrd`, `Ord`, `Hash`) is compared only when tagged `hand-written`;
- a struct's or a variant's fields are one key each (`field ryo_table::ByteSpan::start: Offset`), so an opaque struct
  lists none.
The keys printed are `- <key>` (in api.txt, not built) and `+ <key>` (built, not in api.txt).

"""
import importlib.util, json, os, re, subprocess, sys
from pathlib import Path
from contract_folders import UNIFIED
from source_checkout import REPO

if len(sys.argv) < 3:
    print(__doc__.split("\n\n")[0]); sys.exit(2)
LIB, BUILT = sys.argv[1], sys.argv[2]
ROOT = sys.argv[3] if len(sys.argv) > 3 else os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
HERE = os.path.dirname(os.path.abspath(__file__))

# ------------------------------------------------------------------ type text normalisation
SEG = re.compile(r"\b(?:[A-Za-z_][A-Za-z0-9_]*::)+([A-Za-z_][A-Za-z0-9_]*)")


ALIASES = {}
RUSTDOC_PATHS = {}
CONSUMER_RUSTDOC_FORMAT = None
DEPENDENCY_EXPORTS = {}
LISTED_TYPE_PATHS = {}
PRELUDE_IN_SCOPE = {}
SPLIT_TOP = None
CORE_TRAIT_PATHS = {"core::iter::traits::iterator::Iterator": "core::iter::Iterator",
                  "core::iter::traits::exact_size::ExactSizeIterator": "core::iter::ExactSizeIterator",
                  "core::iter::traits::double_ended::DoubleEndedIterator": "core::iter::DoubleEndedIterator",
                  "core::iter::traits::marker::FusedIterator": "core::iter::FusedIterator",
                  "core::iter::traits::collect::FromIterator": "core::iter::FromIterator",
                  "core::ops::drop::Drop": "core::ops::Drop"}


def listed_alias(match):
    """Expand a listed public re-export, including a type reached through a re-exported module."""
    path = match[0]
    seen = set()
    while path not in seen:
        seen.add(path)
        prefix = path
        expanded = None
        while "::" in prefix:
            if prefix in ALIASES:
                expanded = ALIASES[prefix] + path[len(prefix):]
                break
            prefix = prefix.rsplit("::", 1)[0]
        if expanded is None:
            break
        path = expanded
    return path


def nty(s, owner=None):
    s = s or ""
    s = re.sub(r"\bdyn\s+", "dyn ", s)
    s = re.sub(r"\s+", " ", s).strip()
    s = re.sub(r"\bcrate::", LIB + "::", s)
    s = re.sub(r"\b(?:ryo(?:_\w+)?::)(?:\w+::)*\w+", listed_alias, s)
    if LIB in BENCH_LIBS:
        for _ in range(len(ALIASES) + 1):
            expanded = SEG.sub(lambda m: ALIASES.get(m[0], m[0]), s)
            if expanded == s:
                break
            s = expanded
        if LIB == "profile_tools":
            s = re.sub(r"(?<![\w:])io::", "std::io::", s)
        s = re.sub(r"\bstd::(fmt::Display|error::Error)\b", r"core::\1", s)
    if owner:
        s = re.sub(r"\bSelf\b(?!::)", owner, s)
    # Prelude iterator bounds and their public core::iter paths identify the same traits.
    s = re.sub(r"(?<![\w:])core::iter::(ExactSizeIterator|Iterator)\b", r"\1", s)
    s = re.sub(r"(?<!\w)(?<!::)(?:Clone|Send|Sync)\b(?!::)", lambda m: PRELUDE_IN_SCOPE.get(m[0], m[0]), s)
    s = s.replace(" ", "")
    return "" if s in ("", "()") else s


def function_bounds(gen, where, inherited=()):
    """Compare predicates independently from placement in generic declarations or a where clause."""
    params, predicates = [], set()
    clauses = SPLIT_TOP(where)
    for param in SPLIT_TOP(gen[1:-1]) if gen.startswith("<") and gen.endswith(">") else []:
        bound = re.fullmatch(r"('?[A-Za-z_]\w*)\s*:(?!:)\s*(.+)", param)
        if bound and len(SPLIT_TOP(param, "=")) == 1:
            params.append(bound[1])
            clauses.append(param)
        else:
            params.append(param)
    for clause in clauses:
        bound = re.fullmatch(r"('?[A-Za-z_]\w*)\s*:(?!:)\s*(.+)", clause)
        if bound:
            predicates.update(nty(bound[1] + ":" + limit) for limit in SPLIT_TOP(bound[2], "+"))
        elif clause:
            predicates.add(nty(clause))
    predicates.difference_update(inherited)
    return "<" + ", ".join(params) + ">" if params else gen, ", ".join(sorted(predicates))


def nfn(prefix, params, ret, owner=None, gen="", where=""):
    gen, where = function_bounds(gen, where)
    ps = []
    for p in params:
        p = p.strip()
        if p in ("self", "&self", "&mut self", "mut self") or re.fullmatch(r"&'[a-z_]+ (mut )?self", p):
            ps.append(nty(p) if p.startswith("&") else "self")
            continue
        p = re.sub(r"^[a-z_][A-Za-z0-9_]*\s*:\s*(?!:)", "", p)  # a parameter name, when one is given
        ps.append(nty(p, owner))
    r = nty(ret, owner)
    return f"fn {prefix}{nty(gen)}({', '.join(ps)})" + (f" -> {r}" if r else "") + (f" where {nty(where)}" if where else "")


def strip_args(s):
    i = s.find("<")
    return s if i < 0 else s[:i]


# ------------------------------------------------------------------ the listing, through stub-workspace.py's parser
def listing_keys():
    global SPLIT_TOP
    spec = importlib.util.spec_from_file_location("stub_workspace", os.path.join(HERE, "stub-workspace.py"))
    argv = sys.argv
    sys.argv = [argv[0], ROOT, "/nonexistent"]
    sw = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(sw)
    sys.argv = argv
    crates, bylib = sw.load()
    for folder in UNIFIED:
        listing_path = os.path.join(ROOT, folder, "api.txt")
        if os.path.isfile(listing_path):
            head = open(listing_path).readline()
            m = re.match(r"#\s*(\S+)\s+library\s+(\S+)", head)
            if m:
                c = sw.Crate(folder, m.group(1), m.group(2), os.path.join(ROOT, folder, "spec.md"),
                             sw.read_listing(listing_path))
                c.listing = listing_path
                header = "".join(l for l in open(listing_path) if l.startswith("#"))[:20000]
                c.flat = bool(re.search(r"re-exports every (listed )?(item|one)[^.]*flat", header.replace("\n#", " ")))
                crates.append(c)
                bylib[c.lib] = c
    for c in crates:
        c._last_enum = None
        sw.first_pass(c)
    for c in crates:
        for d in c.defs.values():
            if d.kind == "trait":
                sw.TRAITS[(c.lib, d.name)] = d
    for c in crates:
        sw.second_pass(c, bylib)
    SPLIT_TOP = sw.split_top
    if LIB in bylib:
        PRELUDE_IN_SCOPE.update({name: path for name, path in PRELUDE_BOUNDS.items() if name not in bylib[LIB].byname})
    for crate in crates:
        for definition in crate.defs.values():
            if not definition.private:
                LISTED_TYPE_PATHS.setdefault((crate.lib, definition.name), set()).add(definition.path)
        # The contract's flat public facade exports these definitions for all callers.
        # keys_of checks each export separately; signature spelling follows its identity.
        if crate.flat:
            for d in crate.defs.values():
                if d.mod and not d.private:
                    ALIASES[crate.lib + "::" + d.name] = d.path
        for i, (mod, target, alias) in enumerate(crate.uses):
            if i not in crate.priv_uses:
                exported = "::".join([crate.lib, *mod, alias or target.split("::")[-1]])
                ALIASES[exported] = target
    if LIB in BENCH_LIBS:
        folder = os.path.join(ROOT, "benchmarks")
        with open(os.path.join(folder, "api.txt")) as listing, open(os.path.join(folder, "moves.tsv")) as moves:
            return bench_keys(sw, listing.read(), moves.read()), (sw, bylib)
    if LIB not in bylib:
        raise SystemExit(f"no listing has library {LIB}")
    return keys_of(bylib[LIB], sw), (sw, bylib)


DERIVABLE = re.compile(r"^(Clone|Copy|Debug|Default|PartialEq|Eq|PartialOrd|Ord|Hash)$")


PRELUDE_BOUNDS = {"Clone": "core::clone::Clone", "Send": "core::marker::Send", "Sync": "core::marker::Sync"}


def listed_bounds(bounds, crate):
    """Resolve bare prelude trait names in the contract, preserving qualified and local names."""
    return nty(re.sub(r"(?<![\w:])(?:Clone|Send|Sync)\b(?!::)",
                      lambda m: m[0] if m[0] in crate.byname else PRELUDE_BOUNDS[m[0]], bounds))


def impl_key(generics, trait, owner, predicates, split_top):
    """Compare generic binders by position. Their use sites and constraints remain significant."""
    parts = [generics, trait, owner, predicates]
    if generics.startswith("<") and generics.endswith(">"):
        binders = {}
        for index, param in enumerate(split_top(generics[1:-1])):
            name = re.match(r"(?:const\s+)?('?[A-Za-z_]\w*)", param.strip())
            if name:
                symbol = name[1]
                binders[symbol] = ("'$L" if symbol.startswith("'") else "$T") + str(index)
        if binders:
            names = "|".join(map(re.escape, sorted(binders, key=len, reverse=True)))
            pattern = re.compile(r"(?<![\w:'])(" + names + r")(?![\w'])")
            parts = [pattern.sub(lambda m: binders[m[0]], part) for part in parts]
    gen, implemented, target, restrictions = map(nty, parts)
    return f"impl{gen} {implemented} for {target}" + (f" where {restrictions}" if restrictions else "")


def keys_of(c, sw):
    keys = set()
    for i, (mod, target, alias) in enumerate(c.uses):
        if i not in c.priv_uses:
            exported = "::".join([LIB, *mod, alias or target.split("::")[-1]])
            keys.add(f"use {exported} = {nty(target)}")
    for d in c.defs.values():
        if d.private:
            continue
        own = d.path
        if c.flat and d.mod:
            keys.add(f"use {LIB}::{d.name} = {nty(own)}")
        keys.add(f"{d.kind} {own}{nty(d.gen)}" + (f": {listed_bounds(d.bounds, c)}" if d.bounds else "") + (f" where {nty(d.where)}" if d.where else ""))
        if d.kind in ("struct", "union"):
            body = d.body.strip()
            if body.startswith("{"):
                for i, f in enumerate(sw.split_top(body[1:-1])):
                    f = f.strip()
                    m = re.match(r"^pub\s+([A-Za-z_][A-Za-z0-9_]*)\s*:\s*(.+)$", f)
                    if m:
                        keys.add(f"field {own}::{m.group(1)}: {nty(m.group(2))}")
            elif body.startswith("("):
                for i, f in enumerate(sw.split_top(body[1:-1])):
                    f = f.strip()
                    if f.startswith("pub "):
                        keys.add(f"field {own}::{i}: {nty(f[4:])}")
            for name, ty in d.fields:
                keys.add(f"field {own}::{name}: {nty(ty)}")
        if d.kind == "enum":
            for name, payload in d.variants:
                name = name.strip()
                keys.add(f"variant {own}::{name}")
                payload = payload.strip()
                if payload.startswith("("):
                    for i, f in enumerate(sw.split_top(payload[1:-1])):
                        keys.add(f"field {own}::{name}::{i}: {nty(f)}")
                elif payload.startswith("{"):
                    for f in sw.split_top(payload[1:-1]):
                        m = re.match(r"^(?:pub\s+)?([A-Za-z_][A-Za-z0-9_]*)\s*:\s*(.+)$", f.strip())
                        if m:
                            keys.add(f"field {own}::{name}::{m.group(1)}: {nty(m.group(2))}")
        if d.kind == "trait":
            for m in d.methods:
                keys.add(nfn(f"{own}::{m.name}", m.params, m.ret, gen=m.gen, where=m.where))
            for name, gen, bounds, where in d.assoc:
                keys.add(f"type {own}::{name}{nty(gen)}" + (f": {listed_bounds(bounds, c)}" if bounds else "") + (f" where {nty(where)}" if where else ""))
            for name, ty in d.consts:
                keys.add(f"const {own}::{name}: {nty(ty)}")
        for m in d.inherent:
            if not getattr(m, "private", False):
                _, inherited = function_bounds(d.gen, d.where)
                gen, where = function_bounds(m.gen, m.where, sw.split_top(inherited))
                keys.add(nfn(f"{own}::{m.name}", m.params, m.ret, d.name, gen, where))
        for name, ty, priv in d.inh_consts:
            if not priv:
                keys.add(f"const {own}::{name}: {nty(ty, d.name)}")
    for mod, item in c.free:
        if isinstance(item, sw.Method):
            if not getattr(item, "private", False):
                keys.add(nfn("::".join([LIB, *mod, item.name]), item.params, item.ret, gen=item.gen, where=item.where))
        else:
            m = re.fullmatch(r"pub type (\w+)(.*?)\s*=\s*(.*);", item)
            if m:
                alias = "::".join([LIB, *mod, m[1]])
                keys.add(f"type {alias}{nty(m[2])} = {nty(m[3])}")
    for mod, name, ty, priv in c.consts:
        if not priv:
            keys.add(f"const {'::'.join([LIB, *mod, name])}: {nty(ty)}")
    for name, priv, *_ in c.macros:
        if not priv:
            keys.add(f"macro {LIB}::{name}")
    raw = open(c.listing, errors="replace").read().split("\n") if getattr(c, "listing", None) else []
    for im in c.impls:
        if not im.trait or sw.is_priv(c, im.line):       # an impl listed private (SURFACE 28 Nov) is not public API
            continue
        if DERIVABLE.fullmatch(nty(im.trait).split("::")[-1]) and not (0 < im.line <= len(raw) and "hand-written" in raw[im.line - 1]):
            continue                                     # RECHECK-SHARED 29 Nov: A7: a derive-generated impl is not compared
        trait = im.trait
        head = trait.split("<")[0]
        prelude = {"From": "core::convert::From", "Iterator": "core::iter::Iterator",
                   "Clone": "core::clone::Clone", "ExactSizeIterator": "core::iter::ExactSizeIterator"}
        if head in prelude and head not in c.byname:
            trait = prelude[head] + trait[len(head):]
        keys.add(impl_key(im.gen, trait, im.self_ty, im.where, sw.split_top))
    if c.lib == "ryo_relations":   # the collection pattern's impls, as stub-workspace.py instantiates them
        for mod, item in sw.RELATIONS:
            keys.add(f"impl {nty('ryo_relations::RelationsItem')} for ryo_relations::catalog::collections::relations::{mod}::item::{item}")
    return keys


# ------------------------------------------------------------------ the built side: rustdoc JSON
def render(t):
    """rustdoc JSON type -> Rust text (paths as rustdoc gives them; nty() normalises)"""
    if t is None:
        return ""
    if isinstance(t, str):
        return t
    (k, v), = t.items()
    if k == "primitive":
        return v
    if k == "generic":
        return v
    if k == "resolved_path":
        resolved = RUSTDOC_PATHS.get(str(v.get("id")), {}).get("path", [])
        path = "::".join(resolved) if resolved and (re.fullmatch(r"ryo(?:_\w+)?", resolved[0]) or (LIB in BENCH_LIBS and resolved[0] in BENCH_LIBS)) else v.get("path", v.get("name", ""))
        path = resolve_dependency_path(resolved, path)
        if resolved == ["alloc", "collections", "btree", "map", "BTreeMap"]:
            path = "std::collections::BTreeMap"
        if resolved == ["std", "path", "Path"]:
            path = "std::path::Path"
        return path + render_args(v.get("args"))
    if k == "borrowed_ref":
        return "&" + (v["lifetime"] + " " if v.get("lifetime") else "") + ("mut " if v.get("is_mutable", v.get("mutable")) else "") + render(v["type"])
    if k == "raw_pointer":
        return "*" + ("mut " if v.get("is_mutable", v.get("mutable")) else "const ") + render(v["type"])
    if k == "slice":
        return "[" + render(v) + "]"
    if k == "array":
        return "[" + render(v["type"]) + "; " + str(v["len"]) + "]"
    if k == "tuple":
        return "(" + ", ".join(render(x) for x in v) + ")"
    if k == "impl_trait":
        return "impl " + " + ".join(render_bound(b) for b in v if render_bound(b))
    if k == "dyn_trait":
        parts = [render_poly(p) for p in v.get("traits", [])]
        if v.get("lifetime"):
            parts.append(v["lifetime"])
        return "dyn " + " + ".join(parts)
    if k == "qualified_path":
        st = render(v.get("self_type"))
        return f"{st}::{v.get('name')}" + render_args(v.get("args"))
    if k == "function_pointer":
        sig = v.get("sig", v.get("decl", {}))
        ins = ", ".join(render(x[1]) for x in sig.get("inputs", []))
        out = render(sig.get("output"))
        return f"fn({ins})" + (f" -> {out}" if out else "")
    if k == "infer":
        return "_"
    return str(v)


def render_args(a):
    if not a:
        return ""
    (k, v), = a.items()
    if k == "angle_bracketed":
        parts = []
        for x in v.get("args", []):
            (ak, av), = x.items()
            if ak == "lifetime":
                parts.append(av)
                continue
            parts.append(render(av) if ak == "type" else str(av) if ak == "const" else "_")
        for c in v.get("constraints", v.get("bindings", [])):
            b = c.get("binding", {})
            if "equality" in b:
                eq = b["equality"]
                parts.append(f"{c['name']} = {render(eq.get('type', eq) if isinstance(eq, dict) else eq)}")
            elif "constraint" in b:
                parts.append(f"{c['name']}: " + " + ".join(map(render_bound, b["constraint"])))
        return "<" + ", ".join(parts) + ">" if parts else ""
    if k == "parenthesized":
        ins = ", ".join(render(x) for x in v.get("inputs", []))
        out = render(v.get("output"))
        return f"({ins})" + (f" -> {out}" if out else "")
    return ""


def render_poly(p):
    tr = p.get("trait", {})
    params = p.get("generic_params", [])
    binder = "for<" + ", ".join(param["name"] for param in params) + "> " if params else ""
    path = tr.get("path", tr.get("name", ""))
    canonical = RUSTDOC_PATHS.get(str(tr.get("id")), {}).get("path", [])
    # rustdoc abbreviates prelude bounds even when the listing uses their qualified names.
    if canonical and (re.fullmatch(r"ryo(?:_\w+)?", canonical[0]) or canonical[0] == LIB or canonical[-1] in {*PRELUDE_BOUNDS, "Iterator", "ExactSizeIterator"}):
        identity = "::".join(canonical)
        path = CORE_TRAIT_PATHS.get(identity, identity)
    # The private defining module is part of the signed package's source identity.
    # Its public trait is re-exported at the root of the independent crate.
    if canonical == ["instrumentation", "interface", "Instruments"]:
        path = "instrumentation::Instruments"
    modifier = {"maybe": "?", "maybe_const": "~const "}.get(p.get("modifier"), "")
    return binder + modifier + path.removeprefix("::") + render_args(tr.get("args"))


def render_bound(b):
    if "trait_bound" in b:
        return render_poly(b["trait_bound"])
    if "use" in b:
        # rustdoc format 61 retains an RPIT's explicit lifetime and type captures in order.
        return "use<" + ", ".join(next(iter(arg.values())) for arg in b["use"]) + ">"
    return b.get("outlives", "")


def generic_parts(body, bounds_as_predicates=False):
    """Render the generic declaration and WHERE predicates from a rustdoc item."""
    data = body.get("generics", {})
    params = []
    predicates = []
    for param in data.get("params", []):
        kind, values = next(iter(param["kind"].items()))
        name = param["name"]
        if kind == "const":
            name = "const " + name + ": " + render(values["type"])
        if kind == "type" and values.get("is_synthetic"):
            continue
        bounds = [render_bound(b) for b in values.get("bounds", [])] + values.get("outlives", [])
        if bounds:
            bound = name + ": " + " + ".join(bounds)
            if bounds_as_predicates:
                predicates.append(bound)
            else:
                name = bound
        if values.get("default") is not None:
            name += " = " + render(values["default"])
        params.append(name)
    for pred in data.get("where_predicates", []):
        if "bound_predicate" in pred:
            val = pred["bound_predicate"]
            predicates.append(render(val["type"]) + ": " + " + ".join(map(render_bound, val["bounds"])))
        elif "lifetime_predicate" in pred:
            val = pred["lifetime_predicate"]
            predicates.append(val["lifetime"] + ": " + " + ".join(val["outlives"]))
        else:
            predicates.append(json.dumps(pred, sort_keys=True))
    return ("<" + ", ".join(params) + ">" if params else ""), ", ".join(predicates)


def signature_suffix(body):
    gen, where = generic_parts(body)
    bounds = " + ".join(map(render_bound, body.get("bounds", [])))
    return nty(gen) + (": " + nty(bounds) if bounds else "") + (" where " + nty(where) if where else "")


def compiled_exports(doc):
    """Index Rust's visible module tree using the identities from this crate's own rustdoc."""
    index = doc["index"]
    def item(i):
        return index.get(str(i)) or index.get(i)
    root = item(doc["root"])
    crate_id = root["crate_id"]
    # Rustdoc records the defining path even for an opaque type in a private module. Resolve
    # it to an actual public spelling before comparing signatures, impls and re-export targets.
    exports = {}
    def visible_items(module_id, ancestors):
        """Resolve named and glob exports by identity; explicit bindings shadow wildcard names."""
        named, inherited = {}, {}
        for child_id in item(module_id)["inner"]["module"]["items"]:
            child = item(child_id)
            if not child:
                continue
            kind, body = next(iter(child["inner"].items()))
            if kind == "use" and body["is_glob"]:
                target = body.get("id")
                if child["visibility"] == "public" and target not in ancestors and item(target) and "module" in item(target)["inner"]:
                    for name, ids in visible_items(target, ancestors | {target}).items():
                        inherited.setdefault(name, set()).update(ids)
                continue
            name = body["name"] if kind == "use" else child.get("name")
            if name is None:
                continue
            target = body.get("id") if kind == "use" else child_id
            target_kind = next(iter(item(target)["inner"])) if item(target) else kind
            if target_kind in {"function", "constant", "static", "variant"}:
                namespace = "value"
            elif target_kind in {"macro", "proc_macro"}:
                namespace = "macro"
            else:
                namespace = "type"
            targets = named.setdefault((name, namespace), set())
            if child["visibility"] == "public" and target is not None:
                targets.add(target)
        inherited.update(named)
        return {name: ids for name, ids in inherited.items() if len(ids) == 1}

    # A named module alias already exports the entire module by identity. Its members
    # still supply reachable public paths for signatures, but do not add individual
    # use declarations under every alias of the parent module.
    bindings = {}
    def public_paths(module_id, path, ancestors, aliased_parent=False):
        local_modules = {child_id for child_id in item(module_id)["inner"]["module"]["items"]
                         if item(child_id) and "module" in item(child_id)["inner"]}
        for (name, _namespace), ids in visible_items(module_id, ancestors).items():
            target_id, = ids
            target = item(target_id)
            if not target or target.get("crate_id") != crate_id:
                continue
            public = path + [name]
            exports.setdefault(str(target_id), set()).add("::".join(public))
            if not aliased_parent:
                bindings.setdefault(str(target_id), set()).add("::".join(public))
            if "module" in target["inner"] and target_id not in ancestors:
                public_paths(target_id, public, ancestors | {target_id},
                             aliased_parent or target_id not in local_modules)

    public_paths(doc["root"], [root["name"]], {doc["root"]})
    return exports, bindings


NEUTRAL_PUBLIC_ITEMS = None


def neutral_public_items():
    """Read the signed root public items of the standalone instrumentation package."""
    global NEUTRAL_PUBLIC_ITEMS
    if NEUTRAL_PUBLIC_ITEMS is None:
        listing = Path(__file__).resolve().parents[5] / "tools/perf/instrumentation/interface/checks/api.txt"
        NEUTRAL_PUBLIC_ITEMS = set()
        for line in listing.read_text().splitlines():
            m = re.match(r"^pub (?:struct|enum|trait|type|union|const|static|fn|macro) instrumentation::([A-Za-z_]\w*)\b", line)
            if m:
                NEUTRAL_PUBLIC_ITEMS.add(m[1])
    return NEUTRAL_PUBLIC_ITEMS


def resolve_dependency_path(resolved, path):
    """Resolve a private dependency definition against its built public exports."""
    if not resolved or resolved[0] == LIB:
        return path
    if resolved[0] == "instrumentation" and len(resolved) > 2 and resolved[-1] in neutral_public_items():
        return "instrumentation::" + resolved[-1]
    listed = LISTED_TYPE_PATHS.get((resolved[0], resolved[-1]), ())
    if listed and path not in listed and nty(path) not in listed:
        library = resolved[0]
        if library not in DEPENDENCY_EXPORTS:
            DEPENDENCY_EXPORTS[library] = load_dependency_exports(library)
        exported = DEPENDENCY_EXPORTS[library].get(path, ())
        matches = set(listed).intersection(exported)
        if len(matches) == 1:
            return matches.pop()
    return path


def load_dependency_exports(library):
    """Map a dependency's private definition to its actual public paths as recorded in the defining crate’s compiled rustdoc."""
    artifact = os.path.join(os.path.dirname(os.path.abspath(BUILT)), library + ".json")
    if not os.path.isfile(artifact):
        raise SystemExit(f"missing dependency rustdoc {artifact}; build {library} alongside {LIB} to compare its public exports")
    with open(artifact) as source:
        doc = json.load(source)
    if doc["index"][str(doc["root"])]["name"] != library:
        raise SystemExit(f"expected rustdoc for {library} in {artifact}")
    if doc.get("format_version") != CONSUMER_RUSTDOC_FORMAT:
        raise SystemExit(f"rustdoc format mismatch between {artifact} and {BUILT}")
    exports, _ = compiled_exports(doc)
    return {"::".join(doc["paths"][item_id]["path"]): paths
            for item_id, paths in exports.items() if item_id in doc["paths"]
            and doc["paths"][item_id]["kind"] in {"struct", "enum", "union", "trait", "type_alias", "trait_alias"}}


def built_keys_json(path):
    global CONSUMER_RUSTDOC_FORMAT
    doc = json.load(open(path))
    CONSUMER_RUSTDOC_FORMAT = doc.get("format_version")
    RUSTDOC_PATHS.update(doc.get("paths", {}))
    index = doc["index"]
    root = index[str(doc["root"])] if str(doc["root"]) in index else index[doc["root"]]
    keys, seen = set(), set()
    crate_id = root.get("crate_id", 0)

    if LIB in BENCH_LIBS and root.get("name") != LIB:
        raise SystemExit(f"expected rustdoc for {LIB}, found {root.get('name')}")
    def item(i):
        return index.get(str(i)) or index.get(i)

    exports, bindings = compiled_exports(doc)
    for target_id, paths in exports.items():
        descriptor = RUSTDOC_PATHS.get(target_id)
        if descriptor and "::".join(descriptor["path"]) not in paths:
            # Prefer the declared public type over one of its listed aliases. All candidates
            # come from the built module tree, so a missing export remains observable.
            public = min(paths, key=lambda p: (p in ALIASES, p.count("::"), p))
            descriptor["path"] = public.split("::")

    for target_id, names in bindings.items():
        descriptor = RUSTDOC_PATHS.get(target_id)
        if descriptor and descriptor["kind"] != "module":
            target = "::".join(descriptor["path"])
            keys.update(f"use {name} = {nty(target)}" for name in names if name != target)

    def visit(i, depth=0, module=LIB):
        if i in seen or depth > 40:
            return
        seen.add(i)
        it = item(i)
        if it is None or it.get("crate_id", crate_id) != crate_id:
            return
        vis = it.get("visibility")
        inner = it["inner"]
        (kind, body), = inner.items()
        name = it.get("name")
        if kind == "module":
            for x in body.get("items", []):
                sub = item(x)
                if sub is not None and (sub.get("visibility") == "public" or "use" in sub["inner"]):
                    visit(x, depth + 1, module if depth == 0 else module + "::" + name)
            return
        if kind == "use":
            if vis == "public" and body.get("id") is not None:
                descriptor = doc.get("paths", {}).get(str(body["id"]), {})
                resolved = descriptor.get("path", [])
                target = "::".join(resolved) or body.get("source", "")
                target = resolve_dependency_path(resolved, target)
                if not body["is_glob"] and module + "::" + body["name"] != target:
                    keys.add(f"use {module}::{body['name']} = {nty(target)}")
                visit(body["id"], depth + 1, target.rpartition("::")[0] or module)
            return
        if vis != "public":
            return
        own = "::".join(RUSTDOC_PATHS.get(str(i), {}).get("path", [])) or f"{module}::{name}"
        if kind in ("struct", "union"):
            keys.add(f"{kind} {own}" + signature_suffix(body))
            sk = body.get("kind", {})
            if isinstance(sk, dict) and "plain" in sk:
                for f in sk["plain"].get("fields", []):
                    fi = item(f)
                    if fi and fi.get("visibility") == "public":
                        keys.add(f"field {own}::{fi['name']}: {nty(render(fi['inner']['struct_field']))}")
            elif isinstance(sk, dict) and "tuple" in sk:
                for n, f in enumerate(sk["tuple"]):
                    fi = item(f) if f is not None else None
                    if fi and fi.get("visibility") == "public":
                        keys.add(f"field {own}::{n}: {nty(render(fi['inner']['struct_field']))}")
            for im in body.get("impls", []):
                impl(im, own)
        elif kind == "enum":
            keys.add(f"enum {own}" + signature_suffix(body))
            for v in body.get("variants", []):
                vi = item(v)
                vn = vi["name"]
                keys.add(f"variant {own}::{vn}")
                vk = vi["inner"]["variant"].get("kind")
                if isinstance(vk, dict) and "tuple" in vk:
                    for n, f in enumerate(vk["tuple"]):
                        fi = item(f) if f is not None else None
                        if fi:
                            keys.add(f"field {own}::{vn}::{n}: {nty(render(fi['inner']['struct_field']))}")
                elif isinstance(vk, dict) and "struct" in vk:
                    for f in vk["struct"].get("fields", []):
                        fi = item(f)
                        keys.add(f"field {own}::{vn}::{fi['name']}: {nty(render(fi['inner']['struct_field']))}")
            for im in body.get("impls", []):
                impl(im, own)
        elif kind == "trait":
            keys.add(f"trait {own}" + signature_suffix(body))
            for im in body.get("implementations", []):     # impls on types of other crates (Box<T>, &L)
                impl(im, own)
            for x in body.get("items", []):
                ti = item(x)
                (tk, tb), = ti["inner"].items()
                if tk == "function":
                    keys.add(fn_key(f"{own}::{ti['name']}", tb, None))
                elif tk == "assoc_type":
                    keys.add(f"type {own}::{ti['name']}" + signature_suffix(tb))
                elif tk == "assoc_const":
                    keys.add(f"const {own}::{ti['name']}: {nty(render(tb.get('type')))}")
        elif kind == "function":
            keys.add(fn_key(own, body, None))
        elif kind == "constant":
            keys.add(f"const {own}: {nty(render(body.get('type')))}")
        elif kind == "type_alias":
            keys.add(f"type {own}{signature_suffix(body)} = {nty(render(body['type']))}")
        elif kind == "macro" or kind == "proc_macro":
            keys.add(f"macro {own}")

    def fn_key(prefix, body, owner, inherited=()):
        sig = body.get("sig", body.get("decl", {}))
        params = []
        for pname, pty in sig.get("inputs", []):
            if pname == "self":
                if pty == {"generic": "Self"}:
                    params.append("self")
                elif "borrowed_ref" in pty:
                    params.append("&" + (pty["borrowed_ref"]["lifetime"] + " " if pty["borrowed_ref"].get("lifetime") else "") + ("mut self" if pty["borrowed_ref"].get("is_mutable", pty["borrowed_ref"].get("mutable")) else "self"))
                else:
                    params.append(render(pty))
            else:
                params.append(render(pty))
        gen, where = generic_parts(body)
        if inherited:
            where = ", ".join(dict.fromkeys([*inherited, *SW.split_top(where)])) if where else ", ".join(inherited)
        return nfn(prefix, params, render(sig.get("output")), (owner if LIB in BENCH_LIBS else owner.rsplit("::", 1)[-1]) if owner else None, gen, where)

    def impl(i, owner):
        it = item(i)
        if it is None:
            return
        b = it["inner"]["impl"]
        if b.get("is_synthetic") or b.get("synthetic") or b.get("blanket_impl") is not None or b.get("is_negative"):
            return
        derived = any("automatically_derived" in json.dumps(a) for a in it.get("attrs", []))
        if b.get("trait") is None:
            if derived:
                return
            # Flatten restrictions added by the inherent impl onto each method's signed WHERE clause.
            # Bounds already declared on the struct/enum are checked on that declaration.
            target = item(b.get("for", {}).get("resolved_path", {}).get("id"))
            target_body = next(iter(target["inner"].values())) if target else {}
            type_bounds = set(SW.split_top(generic_parts(target_body, bounds_as_predicates=True)[1]))
            impl_bounds = SW.split_top(generic_parts(b, bounds_as_predicates=True)[1])
            # The benchmark listing preserves impl blocks directly; product listings use method declarations.
            inherited = [] if LIB in BENCH_LIBS else [bound for bound in impl_bounds if bound and bound not in type_bounds]
            for x in b.get("items", []):
                mi = item(x)
                if mi and mi.get("visibility") == "public":
                    (mk, mb), = mi["inner"].items()
                    if mk == "function":
                        keys.add(fn_key(f"{owner}::{mi['name']}", mb, owner, inherited))
                    elif mk == "assoc_const":
                        keys.add(f"const {owner}::{mi['name']}: {nty(render(mb.get('type')), owner)}")
            return
        tr = b["trait"]
        canonical = RUSTDOC_PATHS.get(str(tr.get("id")), {}).get("path", [])
        trait = ("::".join(canonical) or tr.get("path", tr.get("name", ""))) + render_args(tr.get("args"))
        if nty(trait).split("<")[0].endswith("StructuralPartialEq"):
            return   # RECONCILE 29 Nov (scheduler's REVIEW 29 Nov item 5): the marker every derived `PartialEq` adds; no listing writes it
        head = trait.partition("<")[0]
        trait = CORE_TRAIT_PATHS.get(head, head) + trait[len(head):]
        gen, where = generic_parts(b)
        signature = impl_key(gen, trait, render(b["for"]), where, SW.split_top)
        # A named public obligation must exist even when a macro generates its implementation.
        if not derived or signature in want:
            keys.add(signature)

    visit(doc["root"])
    return keys


def built_keys_text(path, sw, bylib):
    """the public-api text form: one item per line, in the notation the listings were written in, read with the same
    parser (struct fields and variants on lines of their own, an impl's methods after it)"""
    lines = []
    for n, raw in enumerate(open(path), 1):
        line = raw.rstrip("\n")
        if line.startswith("# NO LONGER PUBLIC"):            # so a listing itself can be fed in as a self-check
            break
        if "  -- " in line:
            continue
        if (line.strip() and not line.lstrip().startswith("#")) or line.lstrip().startswith("#["):
            lines.append((n, re.split(r"  \[", line, maxsplit=1)[0].rstrip()))
    mine = bylib.get(LIB)
    if mine is None and LIB in BENCH_LIBS:
        mine = sw.Crate("benchmarks", LIB, LIB, os.path.join(ROOT, "benchmarks", "sheet.md"), [])
    if mine is None:
        raise SystemExit(f"no listing has library {LIB}")
    c = sw.Crate(mine.folder, mine.pkg, LIB, mine.sheet, lines)
    c.listing = path
    c.flat = bool(re.search(r"re-exports every (listed )?(item|one)[^.]*flat", open(path).read().replace("\n#", " ")))
    c._last_enum = None
    sw.first_pass(c)
    sw.second_pass(c, bylib)
    return keys_of(c, sw)


BENCH_LIBS = {"profile_tools": "tools/profile_tools", "benchmark_contracts": "tools/benchmark_contracts",
              "benchmark": "tools/benchmark", "ryo_lint_images": "lint_images"}


class RustItem:
    def __init__(self, kind, source, start, end):
        self.kind, self.source, self.start, self.end = kind, source, start, end
        self.children = []

    @property
    def text(self):
        return self.source[self.start:self.end].decode()

    def first(self, kind):
        return next((child for child in self.children if child.kind == kind), None)

    def value(self, kind):
        node = self.first(kind)
        return node.text if node else ""


def rust_items(source):
    """Read Rust syntax, including multiline signatures and nested variants, without executing the source."""
    data = source.encode()
    dump = subprocess.run(["rust-analyzer", "parse"], input=data, stdout=subprocess.PIPE, check=True).stdout
    stack = []
    for line in dump.splitlines():
        m = re.fullmatch(rb"( *)([A-Z_0-9]+)@(\d+)\.\.(\d+)", line)
        if not m:
            continue
        depth = len(m[1]) // 2
        node = RustItem(m[2].decode(), data, int(m[3]), int(m[4]))
        if node.kind == "ERROR":
            raise ValueError(f"invalid Rust declaration near {node.text[:100]!r}")
        if depth == 0:
            root = node
        else:
            stack[depth - 1].children.append(node)
        stack[depth:] = [node]
    return root.children


def bench_sections(listing, sw):
    sections = {}
    mod = None
    for line in listing.splitlines():
        if line == "# PORTS":
            break
        if line.startswith("# "):
            header = line[2:].split()
            mod = tuple(header[1].split("::")) if len(header) == 2 else ()
            if not header or header[0] != BENCH_LIBS[LIB]:
                mod = None
            continue
        if mod is None or not line.strip() or line.lstrip().startswith("///"):
            continue
        # api.txt uses body-free declarations for opaque types, conversions and functions.
        if line.startswith("pub fn ") and re.match(r"[^()]*\((?:&|[A-Z])", line):
            # Anonymous parameters are legal in listing notation. Rust item syntax requires a pattern.
            start = line.index("(")
            end = sw.balanced(line, start)
            args = sw.split_top(line[start+1:end-1])
            line = line[:start+1] + ", ".join("_: " + a for a in args) + line[end-1:]
        if line.startswith("pub struct ") and not any(c in line for c in "{(;"):
            line += ";"
        elif line.startswith("impl") and not line.endswith(("{", "}")):
            line += " {}"
        elif line.startswith("pub fn ") and ")" in line and not line.endswith((";", ",")):
            line += ";" if not line.endswith("(") else ""
        sections.setdefault(mod, []).append(line)
    if not sections:
        raise SystemExit(f"benchmarks/api.txt: no declarations for {LIB}")
    return {mod: "\n".join(lines) for mod, lines in sections.items()}


def use_leaves(tree, split, prefix=""):
    """Expand nested Rust use groups without losing module paths or aliases."""
    tree = tree.strip()
    if "{" in tree:
        base, group = tree.split("{", 1)
        for leaf in split(group.rstrip().removesuffix("}")):
            yield from use_leaves(leaf, split, prefix + base)
    else:
        target, _, alias = tree.partition(" as ")
        target = prefix.rstrip(":") if target == "self" else prefix + target
        yield target, alias or target.split("::")[-1]


def bench_keys(sw, listing, moves):
    image = LIB == "ryo_lint_images"
    prefix = "crates/ryo/benchmarks/lint_images/" if image else BENCH_LIBS[LIB] + "/src/"
    paths = {}
    notes = {}
    for row in moves.splitlines():
        cols = row.split("\t")
        if len(cols) != 6 or not cols[3].startswith(prefix) or not cols[3].endswith(".rs"):
            continue
        rev, src, _, dst, _, note = cols
        mod = tuple(dst[len(prefix):-3].split("/"))
        if mod[-1] in ("mod", "lib") or (image and mod == ("main",)):
            mod = mod[:-1]
        paths[mod] = (rev, src)
        notes[mod] = note

    changed = {mod: rust_items(src) for mod, src in bench_sections(listing, sw).items()}
    overrides = {mod: {it.value("NAME") for it in items if it.value("NAME")} for mod, items in changed.items()}
    keys = set()
    imports = {}
    visited = set()
    # Resolve local nominal types against their module, including imports in pinned source.
    types = {}
    hidden = set()
    pending = []

    def walk(mod):
        if mod in visited:
            return
        visited.add(mod)
        src = ""
        if mod in paths:
            revision, name = paths[mod]
            if name != "-":
                src = subprocess.check_output(["git", "-C", REPO,
                                               "show", revision + ":" + name]).decode()
            else:
                decl = re.search(r"holding only `([^\x60]+)`", notes[mod])
                src = decl[1] if decl else ""
        items = rust_items(src) if src else []
        for item in items:
            if item.kind == "USE":
                tree = item.value("USE_TREE")
                for target, alias in use_leaves(tree, sw.split_top):
                    imports[mod, alias] = target
            if item.kind == "MODULE" and item.value("VISIBILITY") == "pub":
                cfg = " ".join(x.text for x in item.children if x.kind == "ATTR")
                if not re.search(r"cfg\s*\([^)]*(?:test|feature)", cfg):
                    walk(mod + (item.value("NAME"),))
        for item in items:
            name = item.value("NAME")
            if name in overrides.get(mod, set()) or (LIB == "profile_tools" and name == "summarize"):
                continue
            pending.append((mod, item, False))
        pending.extend((mod, item, True) for item in changed.get(mod, []))

    if () not in paths:
        raise SystemExit(f"benchmarks/moves.tsv: missing library root for {LIB}")
    walk(())
    for mod in changed:
        walk(mod)
    if LIB == "benchmark":
        # Restored port modules are declared by the move table even when absent at the older parent revision.
        for owner in re.findall(r"^# ((?:inbound|outbound)::[\w:]+)::\w+\s*$", listing, re.M):
            mod = tuple(owner.split("::"))
            if mod not in paths:
                raise SystemExit("missing retained port move: " + owner)
            walk(mod)
    for mod, it, _ in pending:
        if it.kind in ("STRUCT", "ENUM", "TRAIT", "TYPE_ALIAS"):
            name = it.value("NAME")
            types[mod, name] = "::".join((LIB, *mod, name))
            if it.value("VISIBILITY") != "pub":
                hidden.add(types[mod, name])

    def qualify(s, mod):
        aliases = {"Path": "std::path::Path", "Duration": "std::time::Duration", "OsString": "std::ffi::OsString",
                   "RunReport": "benchmark_contracts::domain::reports::types::RunReport",
                   "WorkerTracing": "benchmark::domain::command_line::types::WorkerTracing"}
        def resolve(m):
            head, _, rest = m[0].partition("::")
            target = imports.get((mod, head), types.get((mod, head), aliases.get(head, head)))
            if target.startswith("self::"):
                target = "::".join((LIB, *mod, target[6:]))
            if target.startswith("super::"):
                parts = list(mod)
                while target.startswith("super::"):
                    parts = parts[:-1]
                    target = target[7:]
                target = "::".join((LIB, *parts, target))
            if target.startswith("ryo_benchmark_contracts::"):
                target = target.removeprefix("ryo_")
            if target == "ryo_benchmark_contracts":
                target = "benchmark_contracts"
            return target + ("::" + rest if rest else "")
        return re.sub(r"\b[A-Za-z_]\w*(?:::\w+)*", resolve, s)

    def add_item(mod, it, parent="", member=False):
        kind = it.kind
        if kind not in ("STRUCT", "ENUM", "TRAIT", "FN", "IMPL", "TYPE_ALIAS", "CONST", "USE"):
            return
        if kind != "IMPL" and not member and it.value("VISIBILITY") != "pub":
            return
        name = it.value("NAME")
        path = "::".join((parent or "::".join((LIB, *mod)), name))
        q = lambda s: qualify(s, mod)
        generics = it.value("GENERIC_PARAM_LIST")
        where = it.value("WHERE_CLAUSE").removeprefix("where").strip().rstrip(",")
        bounds = it.value("TYPE_BOUND_LIST")
        sub = it.first("ASSOC_ITEM_LIST")
        if kind == "IMPL":
            targets = [x.text for x in it.children if x.kind.endswith("_TYPE")]
            if not targets:
                raise ValueError("cannot read impl: " + it.text[:120])
            target = targets[-1]
            if any(strip_args(q(value)) in hidden for value in targets):
                return
            if len(targets) == 2:
                trait = q(targets[0])
                trait = re.sub(r"^From<", "core::convert::From<", trait)
                key = f"impl{nty(q(generics))} {nty(trait)} for {nty(q(target))}"
                keys.add(key + (f" where {nty(q(where))}" if where else ""))
            elif sub:
                owner = q(strip_args(target))
                for child in sub.children:
                    add_item(mod, child, parent=owner)
            return
        if kind == "USE":
            tree = it.value("USE_TREE")
            # Public profile report functions are restated at their root export paths.
            for target, alias in use_leaves(tree, sw.split_top):
                if LIB == "profile_tools" and alias in overrides.get(mod, set()) and target == "report::" + alias:
                    continue
                exported = "::".join((LIB, *mod, alias))
                keys.add(f"use {exported} = {nty(q(target))}")
            return
        if kind == "FN":
            params = []
            for arg in it.first("PARAM_LIST").children:
                if arg.kind == "SELF_PARAM":
                    params.append(arg.text)
                elif arg.kind == "PARAM":
                    ty = next(x for x in reversed(arg.children) if x.kind.endswith("_TYPE"))
                    params.append(q(ty.text))
            ret = q(it.value("RET_TYPE").removeprefix("->").strip())
            keys.add(nfn(path, params, ret, parent if parent and not member else None, q(generics), q(where)))
            return
        if kind in ("CONST", "TYPE_ALIAS"):
            vals = [x.text for x in it.children if x.kind.endswith("_TYPE")]
            ty = nty(q(vals[-1])) if vals else ""
            if kind == "CONST":
                keys.add(f"const {path}: {ty}")
            elif ty:
                keys.add(f"type {path}{nty(q(generics))} = {ty}")
            else:
                keys.add(f"type {path}{nty(q(generics))}" + (": " + nty(q(bounds)) if bounds else ""))
            return
        keys.add(f"{kind.lower()} {path}{nty(q(generics))}" + (": " + nty(q(bounds)) if bounds else "")
                 + (" where " + nty(q(where)) if where else ""))
        if kind == "TRAIT" and sub:
            for child in sub.children:
                add_item(mod, child, member=True, parent=path)
        def fields(node, owner, variant=False):
            for i, field in enumerate(c for c in node.children if c.kind in ("RECORD_FIELD", "TUPLE_FIELD")):
                if not variant and field.value("VISIBILITY") != "pub":
                    continue
                ty = next(x for x in reversed(field.children) if x.kind.endswith("_TYPE"))
                keys.add(f"field {owner}::{field.value('NAME') or i}: {nty(q(ty.text))}")
        for body in it.children:
            if body.kind in ("RECORD_FIELD_LIST", "TUPLE_FIELD_LIST"):
                fields(body, path)
            if body.kind == "VARIANT_LIST":
                for variant in body.children:
                    if variant.kind == "VARIANT":
                        vp = path + "::" + variant.value("NAME")
                        keys.add("variant " + vp)
                        for group in variant.children:
                            fields(group, vp, True)
    for mod, item, listed in pending:
        if not listed:
            add_item(mod, item)
    retained = keys
    keys = set()
    for mod, item, listed in pending:
        if listed:
            add_item(mod, item)
    replaced_methods = {key.partition("(")[0] for key in keys if key.startswith("fn ")}
    retained = {key for key in retained if key.partition("(")[0] not in replaced_methods}
    for mod, note in notes.items():
        owner = "::".join((LIB, *mod))
        variant = re.search(r"`(\w+)` gains main's variant .*?`(\w+),`", note)
        if variant:
            retained.add(f"variant {owner}::{variant[1]}::{variant[2]}")
        opaque = re.search(r"In (.*?) hide the scalar/text/bytes field", note)
        if opaque:
            for name in re.findall(r"\b[A-Z]\w+", opaque[1]):
                ty = owner + "::" + name
                field = next((k for k in retained if k.startswith(f"field {ty}::0: ")), None)
                if not field:
                    continue
                payload = field.split(": ", 1)[1]
                retained.remove(field)
                retained.update((f"impl core::convert::From<{payload}> for {ty}",
                                 f"impl core::convert::From<{ty}> for {payload}"))
                borrow = {"String": "str", "Vec<u8>": "[u8]"}.get(payload)
                if borrow:
                    retained.add(f"impl core::convert::AsRef<{borrow}> for {ty}")
    expected = retained | keys
    if LIB == "benchmark":
        for trait, members in re.findall(r"^# ((?:inbound|outbound)::[\w:]+)\n#   ([\w, ]+)$", listing, re.M):
            owner = LIB + "::" + trait
            methods = {k.partition("(")[0].split("<")[0] for k in expected if k.startswith("fn " + owner + "::")}
            for name in members.split(", "):
                if "fn " + owner + "::" + name not in methods:
                    raise SystemExit(f"benchmarks/api.txt: no moved signature for {owner}::{name}")
    return expected


def matching_rustdoc(dump):
    """Verify the exact public-api display came from this JSON before following its item IDs."""
    text = Path(dump).read_bytes()
    sidecar = Path(dump).with_name(LIB + ".json")
    if sidecar.is_file():
        artifact = sidecar
    else:
        metadata = json.loads(subprocess.check_output([
            "cargo", "metadata", "--no-deps", "--offline", "--format-version", "1",
        ]))
        artifact = Path(metadata["target_directory"]) / "doc" / (LIB + ".json")
    if not artifact.is_file():
        raise SystemExit(f"missing rustdoc artifact {artifact}; place {LIB}.json beside {dump}")
    rendered = subprocess.check_output(["cargo", "public-api", "--rustdoc-json", str(artifact), "-sss"])
    if rendered != text:
        raise SystemExit(f"{dump} differs from the public API rendered from {artifact}")
    return str(artifact)


want, (SW, BYLIB) = listing_keys()
with open(BUILT) as source:
    first = source.readline().strip()
if first == "pub mod " + LIB:
    BUILT = matching_rustdoc(BUILT)
have = (built_keys_json(BUILT) if BUILT.endswith(".json") or first.startswith("{")
        else built_keys_text(BUILT, SW, BYLIB))
if BUILT.endswith(".json") and any("size_of::<usize>()" in key for key in want):
    with open(BUILT) as source:
        triple = json.load(source).get("target", {}).get("triple")
    if triple:
        # rustdoc emits the evaluated array length. Use the compiled target's pointer width.
        cfg = subprocess.check_output(["rustc", "--print", "cfg", "--target", triple], text=True)
        width = re.search(r'^target_pointer_width="(\d+)"$', cfg, re.M)
        if width:
            size = str(int(width[1]) // 8)
            want = {key.replace("core::mem::size_of::<usize>()", size) for key in want}
for k in sorted(want - have):
    print(f"- {k}")
for k in sorted(have - want):
    print(f"+ {k}")
sys.exit(1 if want != have else 0)
