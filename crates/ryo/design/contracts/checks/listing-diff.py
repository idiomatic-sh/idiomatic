#!/usr/bin/env python3
"""listing-diff.py LIBRARY BUILT [CONTRACTS_DIR]: compares a built crate's public API with its drafted api.txt and prints
every item in one and not the other (bead ryo-fmx3.1.13.23.4.111 step 3). Exit 0 and no output when they agree.

LIBRARY is the crate's library name as its listing's header gives it (`ryo_table`, `ryo` for the SDK, `ryo_cli` for the
command line, `ryo_python` .. for the nine languages). BUILT is either
- rustdoc JSON of the built crate (`.json`; nightly `rustdoc -Z unstable-options --output-format json`, which is what
  `cargo public-api` reads), or
- the text `cargo public-api -p <package> -sss` prints (one item per line).

The listing side is read with checks/stub-workspace.py's own parser (its notations: `{ pub a: T }` field groups,
`::{A, B}` variant groups, grouped impls, the collection templates instantiated with its sample relations), so the two
sides are compared as the stub workspace transcribes the listing. Lines under `# NO LONGER PUBLIC`, lines a listing marks
dropped (`  -- `) and every tag (`  [..]`) are ignored.

Both sides are normalised to one key per public item, so that where an item is reached from is not a difference:
- an item is `<library>::<owner>::<name>`: its module path is dropped (an item listed flat at the root and the same item
  in its concept's module are one item); `pub use` lines are not compared (they only add a path);
- a type is written by the last segment of each path (`ryo_table::Position`, `crate::tables::types::Position` and
  `Position` are one type); lifetimes, whitespace and a function's own generic parameters and where clauses are dropped;
  `-> ()` is no return; `Self` in an inherent method is the owner's name;
- a trait impl is `impl <Trait<args>> for <Type>` (the type without its generic arguments); its methods are the trait's,
  so they are not compared again; auto-trait and blanket impls are not public API here (`cargo public-api -sss` omits
  them too), nor is `impl StructuralPartialEq`, which every derived `PartialEq` adds (RECONCILE 29 Nov);
- derive-generated impls are not compared (RECHECK-SHARED 29 Nov, REVIEW-CHECKLIST A7): api.txt omits them (a type's derives
  are written once, `[derives: ..]` on its own line), the text form (`-sss`) drops them, and in rustdoc JSON an impl whose
  `attrs` hold `#[automatically_derived]` is skipped; on the listing side an `impl` line of a derivable std trait (`Clone`,
  `Copy`, `Debug`, `Default`, `PartialEq`, `Eq`, `PartialOrd`, `Ord`, `Hash`) is compared only when tagged `hand-written`;
- a struct's or a variant's fields are one key each (`field ryo_table::ByteSpan::start: Offset`), so an opaque struct
  lists none.
The keys printed are `- <key>` (in api.txt, not built) and `+ <key>` (built, not in api.txt).

Proved 28 Nov on the stub workspace (checks/stub-workspace.py): rustdoc JSON of each of the 30 stub crates (nightly
`rustdoc --output-format json`, its externs from a nightly `cargo check` of the workspace) gives 0 differences for every
crate, and a `pub fn planted_extra(_a: crate::Position) -> crate::Count` appended to the table stub prints
`+ fn ryo_table::planted_extra(Position) -> Count`. Each listing fed in as text gives 0 differences too (a self-check of
the text path)."""
import importlib.util, json, os, re, sys

if len(sys.argv) < 3:
    print(__doc__.split("\n\n")[0]); sys.exit(2)
LIB, BUILT = sys.argv[1], sys.argv[2]
ROOT = sys.argv[3] if len(sys.argv) > 3 else os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
HERE = os.path.dirname(os.path.abspath(__file__))

# ------------------------------------------------------------------ type text normalisation
SEG = re.compile(r"\b(?:[A-Za-z_][A-Za-z0-9_]*::)+([A-Za-z_][A-Za-z0-9_]*)")


def nty(s, owner=None):
    s = s or ""
    s = re.sub(r"\bdyn\s+", "dyn ", s)
    s = re.sub(r"\s+", " ", s).strip()
    s = SEG.sub(r"\1", s)                                   # last segment of every path
    s = re.sub(r"&'[A-Za-z_]+\s*", "&", s)                  # &'a T -> &T
    s = re.sub(r"\bfor\s*<[^<>]*>\s*", "", s)                # for<'a> bounds
    prev = None
    while prev != s:                                        # <'a, 'b, T> -> <T>; T<'a> -> T
        prev = s
        s = re.sub(r"'[A-Za-z_]+\s*,\s*", "", s)
        s = re.sub(r",\s*'[A-Za-z_]+\s*(?=[>,])", "", s)
        s = re.sub(r"<\s*'[A-Za-z_]+\s*>", "", s)
    s = re.sub(r"\s*\+\s*'[A-Za-z_]+", "", s)               # + 'a
    s = re.sub(r"\s*\+\s*\??Sized\b", "", s)                # Sized, ?Sized: implicit or not a difference here
    s = re.sub(r"<([^<>]*?)\s+as\s+[^<>]*?>::", "", s)       # <X as Trait>::Name -> Name
    s = re.sub(r"\((\s*(?:dyn|impl) [^()]*(?:\([^()]*\)[^()]*)*)\)", r"\1", s)   # &(dyn A + B) -> &dyn A + B
    if owner:
        s = re.sub(r"\bSelf\b(?!::)", owner, s)
    s = s.replace(" ", "")
    return "" if s in ("", "()") else s


def nfn(prefix, params, ret, owner=None):
    ps = []
    for p in params:
        p = p.strip()
        if p in ("self", "&self", "&mut self", "mut self") or re.fullmatch(r"&'[a-z_]+ (mut )?self", p):
            ps.append(re.sub(r"&'[a-z_]+ ", "&", p).replace("mut self", "mut self") if p.startswith("&") else "self")
            continue
        p = re.sub(r"^[a-z_][A-Za-z0-9_]*\s*:\s*(?!:)", "", p)  # a parameter name, when one is given
        ps.append(nty(p, owner))
    r = nty(ret, owner)
    return f"fn {prefix}({', '.join(ps)})" + (f" -> {r}" if r else "")


def strip_args(s):
    i = s.find("<")
    return s if i < 0 else s[:i]


# ------------------------------------------------------------------ the listing, through stub-workspace.py's parser
def listing_keys():
    spec = importlib.util.spec_from_file_location("stub_workspace", os.path.join(HERE, "stub-workspace.py"))
    argv = sys.argv
    sys.argv = [argv[0], ROOT, "/nonexistent"]
    sw = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(sw)
    sys.argv = argv
    crates, bylib = sw.load()
    for c in crates:
        c._last_enum = None
        sw.first_pass(c)
    for c in crates:
        for d in c.defs.values():
            if d.kind == "trait":
                sw.TRAITS[(c.lib, d.name)] = d
    for c in crates:
        sw.second_pass(c, bylib)
    if LIB not in bylib:
        raise SystemExit(f"no listing has library {LIB}")
    return keys_of(bylib[LIB], sw), (sw, bylib)


DERIVABLE = re.compile(r"^(Clone|Copy|Debug|Default|PartialEq|Eq|PartialOrd|Ord|Hash)$")


def keys_of(c, sw):
    keys = set()
    for d in c.defs.values():
        if d.private:
            continue
        own = f"{LIB}::{d.name}"
        keys.add(f"{d.kind} {own}")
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
                keys.add(nfn(f"{own}::{m.name}", m.params, m.ret))
            for name, gen, bounds, where in d.assoc:
                keys.add(f"type {own}::{name}")
            for name, ty in d.consts:
                keys.add(f"const {own}::{name}: {nty(ty)}")
        for m in d.inherent:
            if not getattr(m, "private", False):
                keys.add(nfn(f"{own}::{m.name}", m.params, m.ret, d.name))
        for name, ty, priv in d.inh_consts:
            if not priv:
                keys.add(f"const {own}::{name}: {nty(ty, d.name)}")
    for mod, item in c.free:
        if isinstance(item, sw.Method):
            if not getattr(item, "private", False):
                keys.add(nfn(f"{LIB}::{item.name}", item.params, item.ret))
        else:
            m = re.match(r"^pub type ([A-Za-z_][A-Za-z0-9_]*)", item)
            if m:
                keys.add(f"type {LIB}::{m.group(1)}")
    for mod, name, ty, priv in c.consts:
        if not priv:
            keys.add(f"const {LIB}::{name}: {nty(ty)}")
    for name, priv, *_ in c.macros:
        if not priv:
            keys.add(f"macro {LIB}::{name}")
    raw = open(c.listing, errors="replace").read().split("\n") if getattr(c, "listing", None) else []
    for im in c.impls:
        if not im.trait or sw.is_priv(c, im.line):       # an impl listed private (SURFACE 28 Nov) is not public API
            continue
        if DERIVABLE.match(nty(im.trait)) and not (0 < im.line <= len(raw) and "hand-written" in raw[im.line - 1]):
            continue                                     # RECHECK-SHARED 29 Nov: A7: a derive-generated impl is not compared
        keys.add(f"impl {nty(im.trait)} for {strip_args(nty(im.self_ty))}")
    if c.lib == "ryo_relations":   # the collection pattern's impls, as stub-workspace.py instantiates them
        for mod, item in sw.SAMPLES:
            keys.add(f"impl RelationsItem for {item}")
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
        return v.get("path", v.get("name", "")) + render_args(v.get("args"))
    if k == "borrowed_ref":
        return "&" + ("mut " if v.get("is_mutable", v.get("mutable")) else "") + render(v["type"])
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
                continue
            parts.append(render(av) if ak == "type" else str(av) if ak == "const" else "_")
        for c in v.get("constraints", v.get("bindings", [])):
            b = c.get("binding", {})
            if "equality" in b:
                eq = b["equality"]
                parts.append(f"{c['name']} = {render(eq.get('type', eq) if isinstance(eq, dict) else eq)}")
        return "<" + ", ".join(parts) + ">" if parts else ""
    if k == "parenthesized":
        ins = ", ".join(render(x) for x in v.get("inputs", []))
        out = render(v.get("output"))
        return f"({ins})" + (f" -> {out}" if out else "")
    return ""


def render_poly(p):
    tr = p.get("trait", {})
    return tr.get("path", tr.get("name", "")) + render_args(tr.get("args"))


def render_bound(b):
    if "trait_bound" in b:
        return render_poly(b["trait_bound"])
    return ""


def built_keys_json(path):
    doc = json.load(open(path))
    index = doc["index"]
    root = index[str(doc["root"])] if str(doc["root"]) in index else index[doc["root"]]
    keys, seen = set(), set()
    crate_id = root.get("crate_id", 0)

    def item(i):
        return index.get(str(i)) or index.get(i)

    def visit(i, depth=0):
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
                    visit(x, depth + 1)
            return
        if kind == "use":
            if vis == "public" and body.get("id") is not None:
                visit(body["id"], depth + 1)
            return
        if vis != "public":
            return
        own = f"{LIB}::{name}"
        if kind in ("struct", "union"):
            keys.add(f"{kind} {own}")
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
                impl(im, name)
        elif kind == "enum":
            keys.add(f"enum {own}")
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
                impl(im, name)
        elif kind == "trait":
            keys.add(f"trait {own}")
            for im in body.get("implementations", []):     # impls on types of other crates (Box<T>, &L)
                impl(im, name)
            for x in body.get("items", []):
                ti = item(x)
                (tk, tb), = ti["inner"].items()
                if tk == "function":
                    keys.add(fn_key(f"{own}::{ti['name']}", tb, None))
                elif tk == "assoc_type":
                    keys.add(f"type {own}::{ti['name']}")
                elif tk == "assoc_const":
                    keys.add(f"const {own}::{ti['name']}: {nty(render(tb.get('type')))}")
        elif kind == "function":
            keys.add(fn_key(own, body, None))
        elif kind == "constant":
            keys.add(f"const {own}: {nty(render(body.get('type')))}")
        elif kind == "type_alias":
            keys.add(f"type {own}")
        elif kind == "macro" or kind == "proc_macro":
            keys.add(f"macro {own}")

    def fn_key(prefix, body, owner):
        sig = body.get("sig", body.get("decl", {}))
        params = []
        for pname, pty in sig.get("inputs", []):
            if pname == "self":
                if pty == {"generic": "Self"}:
                    params.append("self")
                elif "borrowed_ref" in pty:
                    params.append("&mut self" if pty["borrowed_ref"].get("is_mutable", pty["borrowed_ref"].get("mutable")) else "&self")
                else:
                    params.append(render(pty))
            else:
                params.append(render(pty))
        return nfn(prefix, params, render(sig.get("output")), owner)

    def impl(i, owner):
        it = item(i)
        if it is None:
            return
        b = it["inner"]["impl"]
        if b.get("is_synthetic") or b.get("synthetic") or b.get("blanket_impl") is not None or b.get("is_negative"):
            return
        if any("automatically_derived" in json.dumps(a) for a in it.get("attrs", [])):
            return   # RECHECK-SHARED 29 Nov: A7: a derive-generated impl is not compared (api.txt omits it)
        if b.get("trait") is None:
            for x in b.get("items", []):
                mi = item(x)
                if mi and mi.get("visibility") == "public":
                    (mk, mb), = mi["inner"].items()
                    if mk == "function":
                        keys.add(fn_key(f"{LIB}::{owner}::{mi['name']}", mb, owner))
                    elif mk == "assoc_const":
                        keys.add(f"const {LIB}::{owner}::{mi['name']}: {nty(render(mb.get('type')), owner)}")
            return
        tr = b["trait"]
        trait = tr.get("path", tr.get("name", "")) + render_args(tr.get("args"))
        if nty(trait).split("<")[0].endswith("StructuralPartialEq"):
            return   # RECONCILE 29 Nov (scheduler's REVIEW 29 Nov item 5): the marker every derived `PartialEq` adds; no listing writes it
        keys.add(f"impl {nty(trait)} for {strip_args(nty(render(b['for'])))}")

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
    mine = bylib[LIB]
    c = sw.Crate(mine.folder, mine.pkg, LIB, mine.sheet, lines)
    c.listing = path
    c._last_enum = None
    sw.first_pass(c)
    sw.second_pass(c, bylib)
    return keys_of(c, sw)


want, (SW, BYLIB) = listing_keys()
have = (built_keys_json(BUILT) if BUILT.endswith(".json") or open(BUILT).read(1) == "{"
        else built_keys_text(BUILT, SW, BYLIB))
for k in sorted(want - have):
    print(f"- {k}")
for k in sorted(have - want):
    print(f"+ {k}")
sys.exit(1 if want != have else 0)
