#!/usr/bin/env python3
"""dataflow.py [CONTRACTS_DIR]: the interface DAG of the drafted crates (bead ryo-fmx3.1.13.23.4.132).

Owner, 29 Nov: "we're going to need to create a DAG of every single interface. we need to prove the data flow before we
commit." Re-runnable: it reads every api.txt (USE CASES, PORTS and FACTORIES; never NO LONGER PUBLIC) through the stub
generator's parser (checks/stub-workspace.py), so a listing that the stub check reads is a listing this check reads.

Nodes: every use-case trait (an edge's USE CASES functions are its entries), port trait, environment trait (`<Name>Env`),
factory (a FACTORIES function, or the `new` of a type that implements an interface) and adapter (a type a listed `impl`
or a factory's `-> impl` makes implement an interface; a crate's private implementations, named on an `IMPLEMENTS`
comment line of its listing, are one node `<lib> (private)`).
Edges: `calls` (a method's parameter, an associated type's bound or a held field names another interface), `implements`
(an adapter or a factory's opaque answer implements an interface), `builds` (a factory makes an adapter; an edge's
composition calls a factory: the compositions are checks/dataflow_paths.py's, the ones the composition probe type-checks),
`extends` (a supertrait); each `calls` edge carries `passes <Type>`: the crate types on the callee's signatures.
Writes dataflow.dot and dataflow.mmd (one subgraph per namespace) and dataflow.md (the readable DAG and the three paths).
Fails on: a cycle between crates or between interfaces; an interface with no implementation; a use case no edge reaches;
a type consumed with no producer upstream; hot data (cells, columns, readers, the tree, a table handle) crossing outside
table/store/tree except at the named points (gate-nocopy.md: pack then renumber for cross-file (M3, M4), findings decoded at the end, the
cache written to disk); a path step (checks/dataflow_paths.py) whose call or type is not on the listing."""
import os, re, sys, importlib.util, collections

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = sys.argv[1] if len(sys.argv) > 1 else os.path.dirname(HERE)

def load_module(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    mod = importlib.util.module_from_spec(spec)
    argv, sys.argv = sys.argv, [path, ROOT]
    try: spec.loader.exec_module(mod)
    finally: sys.argv = argv
    return mod

sw = load_module("stub_workspace", os.path.join(HERE, "stub-workspace.py"))
paths = load_module("dataflow_paths", os.path.join(HERE, "dataflow_paths.py"))

# ------------------------------------------------------------------ parse (the stub generator's passes, lines kept)
_LINE = [0]
_orig_add_fn = sw.add_fn
def _add_fn(c, rest, const, cur, n):
    _LINE[0] = n; _orig_add_fn(c, rest, const, cur, n)
sw.add_fn = _add_fn
_orig_method_init = sw.Method.__init__
def _method_init(self, *a, **k):
    _orig_method_init(self, *a, **k); self.line = _LINE[0]
sw.Method.__init__ = _method_init

crates, bylib = sw.load()
sw.BYLIB = bylib
for c in crates:
    c._last_enum = None
    sw.first_pass(c)
for c in crates:
    for d in c.defs.values():
        if d.kind == "trait": sw.TRAITS[(c.lib, d.name)] = d
for c in crates:
    sw.second_pass(c, bylib)
for c in crates:
    sw.REEXPORT[c.lib] = {}
    for ui, (mod, target, alias) in enumerate(c.uses):
        if not mod: sw.REEXPORT[c.lib][(alias or target.rstrip("!").split("::")[-1])] = target.rstrip("!")
    for d in c.defs.values(): sw.REEXPORT[c.lib].setdefault(d.name, d.path)

def sections(listing):
    """line number -> section name (USE CASES, PORTS, FACTORIES), or None outside them"""
    out, cur = {}, None
    found = []
    for n, raw in enumerate(open(listing, errors="replace"), 1):
        if re.fullmatch(r"# [A-Z][A-Z ]+\n?", raw) and raw[2:].strip() not in {
                "USE CASES", "PORTS", "FACTORIES", "NO LONGER PUBLIC"}:
            raise ValueError(f"{listing}:{n}: unexpected public heading {raw.strip()}")
        if raw.startswith("# USE CASES"): cur = "USE CASES"
        elif raw.startswith("# PORTS"): cur = "PORTS"
        elif raw.startswith("# FACTORIES"): cur = "FACTORIES"
        elif raw.startswith("# NO LONGER PUBLIC"): cur = None
        if re.match(r"^# (?:USE CASES|PORTS|FACTORIES|NO LONGER PUBLIC)(?:$| \()", raw):
            found.append(raw[2:].split(" (")[0].strip())
        out[n] = cur
    if found != ["USE CASES", "PORTS", "FACTORIES", "NO LONGER PUBLIC"]:
        raise ValueError(f"{listing}: missing, duplicate or misplaced public headings: {found}")
    return out

bench_listing = os.path.join(ROOT, "benchmarks", "api.txt")
with open(bench_listing) as source:
    headings = set(source.read().splitlines())
for heading in ("# Benchmark process and tool contracts", "# tools/profile_tools", "# lint_images"):
    if heading not in headings:
        raise ValueError(f"{bench_listing}: missing {heading}")

SECTION = {c.listing: sections(c.listing) for c in crates}
def sec(c, n): return SECTION[c.listing].get(n)

NAMESPACE = lambda c: c.folder.split("/")[0]
# RECONCILE 29 Nov (application/project REVIEW 29 Nov item 2): a crate is labelled by its library (`ryo_cross_file` -> cross_file), the folder only for the SDK
SHORT = {c.lib: (c.lib[4:] if c.lib.startswith("ryo_") else c.folder.split("/")[-1]) for c in crates}
EDGES = {"ryo", "ryo_cli"}
DOMAIN_LIBS = {c.lib for c in crates if NAMESPACE(c) == "domain"}
LANG_LIBS = {c.lib for c in crates if c.folder == "languages"}

# ------------------------------------------------------------------ resolution of names in signatures
TYPE_RE = re.compile(r"\b(ryo_[a-z_]+|ryo)::((?:[A-Za-z_][A-Za-z0-9_]*::)*[A-Za-z_][A-Za-z0-9_]*)")

def resolve(lib, rest):
    """(lib, rest-of-path) -> (crate, Def) of a definition, following root re-exports; or None"""
    if lib not in bylib: return None
    c = bylib[lib]
    full = f"{lib}::{rest}"
    if full in c.defs: return c, c.defs[full]
    for module, target, alias in c.uses:
        exported = "::".join([lib, *module, alias or target.split("::")[-1]])
        if exported == full and target in c.defs:
            return c, c.defs[target]
    name = rest.split("::")[-1]
    if not name[:1].isupper(): return None
    tgt = sw.REEXPORT.get(lib, {}).get(name)
    if tgt and tgt.split("::")[0] != lib and tgt.split("::")[0] in bylib:
        return resolve(tgt.split("::")[0], tgt.split("::", 1)[1])
    cands = c.byname.get(name, [])
    if len(cands) == 1: return c, cands[0]
    for d in cands:
        if d.path.endswith(rest): return c, d
    if cands: return c, cands[0]
    for mod, target, alias in c.uses:   # a module re-export (`pub use ryo::linter::LintRequest = ryo_lint::LintRequest`)
        if (alias or target.split("::")[-1]) == name and target.split("::")[0] in bylib and target.split("::")[0] != lib:
            return resolve(target.split("::")[0], target.split("::", 1)[1])
    return None

def names_in(text):
    """every (crate, Def) named in a signature text, in order, once"""
    out, seen = [], set()
    for m in TYPE_RE.finditer(text or ""):
        r = resolve(m.group(1), m.group(2))
        if r and r[1].path not in seen:
            seen.add(r[1].path); out.append(r)
    return out

def traits_in(text): return [(c, d) for c, d in names_in(text) if d.kind == "trait"]
def types_in(text): return [(c, d) for c, d in names_in(text) if d.kind in ("struct", "enum", "union")]

# ------------------------------------------------------------------ nodes
class Node:
    def __init__(s, nid, kind, crate, label, line=0):
        s.id, s.kind, s.crate, s.label, s.line = nid, kind, crate, label, line
NODES = {}
def node(nid, kind, crate, label, line=0):
    if nid not in NODES: NODES[nid] = Node(nid, kind, crate, label, line)
    return NODES[nid]

TRAIT_DEF = {}   # trait path -> (crate, Def)
for c in crates:
    for d in c.defs.values():
        if d.kind != "trait": continue
        s = sec(c, d.line)
        if s is None: continue
        if d.name.endswith("Env"): kind = "env"
        elif s == "PORTS": kind = "port"
        elif NAMESPACE(c) == "domain": kind = "interface"
        else: kind = "use case"
        if s == "FACTORIES" and kind != "env": kind = "port"
        node(d.path, kind, c, d.name, d.line); TRAIT_DEF[d.path] = (c, d)

STD_TRAITS = set(sw.STD_METHODS) | {"From", "TryFrom", "Iterator", "IntoIterator", "Fn", "FnMut", "FnOnce", "Layer",
                                    "Subscriber", "AsRef", "Ord", "PartialOrd", "Error"}
def is_interface(trait_text):
    r = names_in(trait_text)
    return r[0][1].path if r and r[0][1].kind == "trait" and r[0][1].path in NODES else None

EDGE_LIST = []   # (src, dst, kind, passes)
def edge(src, dst, kind, passes=()):
    if src == dst: return
    EDGE_LIST.append((src, dst, kind, tuple(passes)))

# a crate's private body: one node `<lib> (private)` per crate. It implements what the listing's `IMPLEMENTS` comment lines
# name (execute's PlanInputs, Resources, ScreenFile) and calls what its `# ryo_x::{..}` use lines and `CALLS` comment
# lines name; each adapter of the crate reaches it (the body is what the adapter runs).
PRIVATE_IMPLS = collections.defaultdict(set)
PRIVATE_CALLS = collections.defaultdict(set)
for c in crates:
    lines = open(c.listing, errors="replace").read().split("\n")
    for i, raw in enumerate(lines):
        if raw.startswith("# NO LONGER PUBLIC"):
            break
        subject = re.match(r"^# (ryo_\w+) (?:CALLS|IMPLEMENTS)\b", raw)
        if subject and subject[1] != c.lib:
            continue
        if not raw.startswith("#"): continue
        for word, store in (("IMPLEMENTS", PRIVATE_IMPLS), ("CALLS", PRIVATE_CALLS)):
            if word not in raw: continue
            # the paragraph: this line, the next comment line, and the indented (`#   `) lines after it (DATAFLOW 29 Nov:
            # was the next line only, so the languages' five-line CALLS paragraph lost its last three lines)
            text, j = raw, i + 1
            while j < len(lines) and lines[j].startswith("#") and not re.search(r"\b(?:CALLS|IMPLEMENTS)\b", lines[j]) and (j == i + 1 or re.match(r"^#\s{2,}\S", lines[j])):
                text += " " + lines[j]; j += 1
            text = re.split(r"\b" + ("IMPLEMENTS" if word == "CALLS" else "CALLS") + r"\b", text.split(word, 1)[1])[0]
            if word == "IMPLEMENTS" and c.lib in EDGES:
                for interface, marker in re.findall(r"`([\w:]+)`\s*\(`?([A-Z]\w*)<", text):
                    target = is_interface(interface)
                    if target:
                        src = f"{c.lib}::{marker}"
                        node(src, "adapter", c, marker, i + 1)
                        edge(src, target, "implements")
            for m in re.finditer(r"`([^`]+)`", text):
                for cc, d in traits_in(m.group(1).replace("<language>", c.lib[4:])):
                    if d.path in NODES:
                        store[c.lib].add(d.path)
        um = re.match(r"^#\s+(ryo_[a-z_]+)::(\{[^}]*\}|[A-Za-z_:]+)", raw)
        if um and um.group(1) != c.lib and um.group(1) in bylib:
            body = um.group(2).strip("{}")
            for name in [x.strip() for x in body.split(",")]:
                r = resolve(um.group(1), name)
                if r and r[1].kind == "trait" and r[1].path in NODES: PRIVATE_CALLS[c.lib].add(r[1].path)
for lib in sorted(set(PRIVATE_IMPLS) | set(PRIVATE_CALLS)):
    pid = f"{lib} (private)"
    node(pid, "adapter", bylib[lib], f"{SHORT[lib]} body")
    for t in sorted(PRIVATE_IMPLS.get(lib, ())): edge(pid, t, "implements")
    for t in sorted(PRIVATE_CALLS.get(lib, ())): edge(pid, t, "calls", ["private use"])

def body_of(nid):
    """DATAFLOW 29 Nov: a crate's factories and entries run its private body (a factory's value is the crate's private
    code; an edge's entry is), so they reach it: the command line's entry reaches its `Cells` call, a language's
    `linked()` its author-library calls; before, only a listed adapter reached the body, and a crate with none (the
    command line, the nine languages) left its `CALLS` lines unreached"""
    pid = f"{NODES[nid].crate.lib} (private)"
    if pid in NODES and pid != nid: edge(nid, pid, "calls", ["body"])

# adapters: listed impls of an interface trait
def adapter_id(c, self_ty):
    base = re.match(sw.PATH_RE, self_ty)
    base = base.group(0) if base else self_ty
    if base.startswith("std::") or base.startswith("&") or base in ("Box",): return None
    r = resolve(base.split("::")[0], base.split("::", 1)[1]) if "::" in base else None
    return r[1].path if r else base

IMPLS = []   # (crate, Impl, trait path, adapter id)
for c in crates:
    for im in c.impls:
        if not im.trait: continue
        t = is_interface(im.trait)
        if t is None: continue
        if re.match(r"^(std::boxed::Box|Box|&)", im.self_ty.strip()) or im.self_ty.strip().startswith("&"):
            continue   # a forwarding impl is not an implementation
        a = adapter_id(c, im.self_ty)
        if a is None: continue
        node(a, "adapter", c, a.split("::")[-1], im.line)
        IMPLS.append((c, im, t, a))
        edge(a, t, "implements")
        if f"{c.lib} (private)" in NODES and a != f"{c.lib} (private)": edge(a, f"{c.lib} (private)", "calls", ["body"])

# factories: FACTORIES functions, and the `new` of an adapter in any section
FACTORY = {}   # node id -> (crate, Method, owner Def or None)
def method_owner_of(c, m):
    for d in c.defs.values():
        if m in d.inherent: return d
    return None
for c in crates:
    for mod, item in c.free:
        if isinstance(item, sw.Method) and sec(c, item.line) == "FACTORIES":
            fid = f"{c.lib}::{'::'.join(mod + [item.name]) if mod else item.name}"
            node(fid, "factory", c, ("::".join(mod[-1:] + [item.name])) + "()", item.line); FACTORY[fid] = (c, item, None)
    for d in c.defs.values():
        for m in d.inherent:
            s = sec(c, m.line)
            receiver = m.params and re.match(r"^(?:&(?:'\w+\s+)?(?:mut\s+)?|mut\s+)?self(?:$|\s*:)", m.params[0].strip())
            if s == "FACTORIES" and receiver:
                fid = f"{d.path}::{m.name}"
                node(fid, "method", c, f"{d.name}::{m.name}()", m.line)
                if d.path in NODES:
                    edge(d.path, fid, "calls", ["receiver"])
                continue
            if s == "FACTORIES" or (m.name == "new" and d.path in NODES and NODES[d.path].kind == "adapter"):
                fid = f"{d.path}::{m.name}"
                node(fid, "factory", c, f"{d.name}::{m.name}()", m.line); FACTORY[fid] = (c, m, d)
    if c.lib in EDGES:   # an edge's USE CASES functions are its entries
        for mod, item in c.free:
            if isinstance(item, sw.Method) and sec(c, item.line) == "USE CASES":
                eid = f"{c.lib}::{'::'.join(mod + [item.name])}"
                node(eid, "entry", c, "::".join(mod[-1:] + [item.name]) + "()", item.line); FACTORY[eid] = (c, item, None)
        for d in c.defs.values():
            for m in d.inherent:
                if sec(c, m.line) == "USE CASES":
                    eid = f"{d.path}::{m.name}"
                    node(eid, "entry", c, f"{d.name}::{m.name}()", m.line); FACTORY[eid] = (c, m, d)

for fid in FACTORY: body_of(fid)

# ------------------------------------------------------------------ edges
def sig_text(m): return " ".join([m.gen or "", " ".join(m.params), m.ret or "", m.where or ""])
def param_text(m): return " ".join([m.gen or "", " ".join(m.params), m.where or ""])

def held_traits(c, text, depth=0, seen=None):
    """traits named in `text`, directly or through the public fields of the crate types it names (two levels)"""
    seen = seen if seen is not None else set()
    out = [d.path for _, d in traits_in(text) if d.path in NODES]
    if depth >= 2: return out
    for cc, d in types_in(text):
        if d.path in seen: continue
        seen.add(d.path)
        inner = d.body + " " + " ".join(t for _, t in d.fields) + " " + " ".join(p for _, p in d.variants)
        out += held_traits(cc, inner, depth + 1, seen)
    return out

def own_types(text):
    return [d.path for _, d in types_in(text)]

# trait -> trait: method parameters (and bounds), associated-type bounds, supertraits
for tp, (c, d) in TRAIT_DEF.items():
    for m in d.methods:
        for t in held_traits(c, param_text(m)):
            edge(tp, t, "calls", own_types(param_text(m)))
        for t in [x.path for _, x in traits_in(m.ret) if x.path in NODES]:
            edge(tp, t, "calls", own_types(m.ret))       # a lent handle (`-> Box<dyn NumberedReader>`)
    for name, gen, bounds, where in d.assoc:
        for t in [x.path for _, x in traits_in(bounds + " " + where) if x.path in NODES]:
            edge(tp, t, "calls", [name])
    for sup in sw.split_top(d.bounds, "+") if d.bounds else []:
        for cc, x in traits_in(sup):
            if x.path in NODES: edge(tp, x.path, "extends")
        if "::" not in sup and re.fullmatch(r"[A-Z]\w*", sup.strip()):   # a supertrait written bare: the crate's own
            r = resolve(c.lib, sup.strip())
            if r and r[1].path in NODES: edge(tp, r[1].path, "extends")

# An implementation can quantify a caller's store as well as the collaborators held by its receiver.
pool = "ryo_store::column_pool::interface::ColumnPool"
for c, im, t, a in IMPLS:
    bounds = sw.split_top(im.gen[1:-1] if im.gen else "") + sw.split_top(im.where or "")
    for bound in bounds:
        parameter = bound.partition(":")[0].strip()
        if not re.fullmatch(r"\w+", parameter) or not re.search(r"\b" + parameter + r"\b", im.self_ty):
            continue
        for x in held_traits(c, bound):
            if x != pool and (x != t or a == "ryo_operators::kernels::swapped::value::Swapped"):
                edge(a, x, "calls", ["held"])

# factory -> adapter (builds) and factory -> trait (implements, for `-> impl Trait`); the built adapter holds what
# the factory takes
for fid, (c, m, owner) in FACTORY.items():
    if NODES[fid].kind == "entry": continue
    built = None
    if owner is not None and m.ret.strip() in ("Self", owner.name) or (owner is not None and owner.path in NODES and m.name == "new"):
        if owner.path not in NODES:
            node(owner.path, "value", c, owner.name)
        built = owner.path
    else:
        rs = [d.path for _, d in names_in(m.ret)]
        if rs and rs[0] in NODES and NODES[rs[0]].kind == "adapter": built = rs[0]
        elif rs and m.ret.strip().startswith(("ryo", "Result")):
            for _, d in names_in(m.ret):
                if d.kind != "trait":
                    a = node(d.path, "adapter" if d.path in NODES and NODES[d.path].kind == "adapter" else "value", bylib[d.path.split("::")[0]], d.name)
                    built = d.path; break
    imp = re.match(r"^impl\s+(.+)$", m.ret.strip())
    if imp:
        for b in sw.split_top(imp.group(1), "+"):
            t = is_interface(b.strip())
            if t: edge(fid, t, "implements")
    # A port factory may hide the listed private adapter in its sibling adapters module.
    if imp and "::factory::" in fid:
        parent, selected = fid.rsplit("::factory::", 1)
        adapter_mod = parent + "::adapters::" + selected + "::adapter::"
        adapters = [d for d in c.defs.values() if d.private and d.kind == "struct" and d.path.startswith(adapter_mod)]
        if len(adapters) == 1:
            adapter = adapters[0]
            built = adapter.path
            node(built, "adapter", c, adapter.name, adapter.line)
            for _, trait in traits_in(imp[1]):
                if trait.path in TRAIT_DEF:
                    edge(built, trait.path, "implements")
    if built and built in NODES:
        edge(fid, built, "builds")
    holder = built if built in NODES else fid
    for x in held_traits(c, param_text(m)):
        edge(holder, x, "calls", own_types(param_text(m)) or ["held"])
    for parameter, env_path in re.findall(r"\b(\w+):\s*([\w:]+Env)\b", m.where or ""):
        for _, env in traits_in(env_path):
            for name, _, bounds, _ in env.assoc:
                if f"{parameter}::{name}" in m.params:
                    for x in held_traits(c, bounds):
                        edge(holder, x, "calls", [name])
    if owner is not None:
        # a held field of the built struct (LintPorts, ValidatePorts) names the ports the adapter calls
        for cc, d in types_in(" ".join(m.params)):
            inner = d.body + " " + " ".join(t for _, t in d.fields)
            for x in held_traits(cc, inner):
                edge(holder, x, "calls", [d.name])

# entries: the traits their parameters name (`WorkerPool::over(Arc<dyn SchedulerPort>, ..)`)
for fid, (c, m, owner) in FACTORY.items():
    if NODES[fid].kind != "entry": continue
    for x in held_traits(c, param_text(m)):
        edge(fid, x, "calls", own_types(param_text(m)))

# an edge's compositions (checks/dataflow_paths.py: the wiring the probe type-checks): entry -> factory, entry -> use case
# The default kit is a real linked external value; it has no generated product stub.
GraphOwner = collections.namedtuple("GraphOwner", "lib folder")
instrumentation_owner = GraphOwner("instrumentation", "tools/perf/instrumentation/interface")
SHORT[instrumentation_owner.lib] = "instrumentation"
neutral_listing = os.path.abspath(os.path.join(ROOT, "../../../../tools/perf/instrumentation/interface/checks/api.txt"))
with open(neutral_listing) as source:
    for line, signature in enumerate(source, 1):
        if signature.strip() == "pub struct instrumentation::Off":
            node("instrumentation::Off", "value", instrumentation_owner, "Off", line)

COMPOSED_CALLS = []
for entry, used in paths.COMPOSITIONS.items():
    if entry not in NODES:
        COMPOSED_CALLS.append(("missing entry", entry)); continue
    for u in used:
        if u in NODES:
            concrete = NODES[u].kind in ("factory", "adapter", "value")
            edge(entry, u, "builds" if concrete else "calls", ["composition"])
        else:
            COMPOSED_CALLS.append((entry, u))

# ------------------------------------------------------------------ checks
FAILS = []
def fail(kind, text): FAILS.append((kind, text))

# The store listing and its section 5 describe the pool calls hidden inside these methods.
store = bylib["ryo_store"]
pool_methods = {m.name: m for m in TRAIT_DEF[pool][1].methods} if pool in TRAIT_DEF else {}
pool_calls = {
    ("Stores", "worker"): ("share",),
    ("Store", "write"): ("list", "take"),
    ("Store", "write_prefix"): ("list", "take"),
    ("WorkerTable", "drop"): ("give",),
    ("WorkerWriter", "drop"): ("give",),
}
pool_types = "ryo_store::column_pool::types::PoolColumns"
pool_arguments = {"share": ["ryo_table::WorkerShare"], "list": ["ryo_table::Count"],
                  "take": ["ryo_table::RowCount", "ryo_table::Count", "&mut " + pool_types], "give": [pool_types]}
for (owner, method), calls in pool_calls.items():
    source = "ryo_store::" + owner
    caller = next((m for im in store.impls if adapter_id(store, im.self_ty) == source for m in im.methods
                   if m.name == method), None)
    definition = store.defs.get(source)
    if not caller and definition:
        caller = next((m for m in definition.inherent if m.name == method), None)
    if not caller or not definition:
        fail("pool", f"missing listed {owner}::{method}")
        continue
    node(source, "value", store, owner, definition.line)
    src = source + "::" + method
    node(src, "method", store, owner + "::" + method, caller.line)
    edge(source, src, "calls")
    for name in calls:
        target = pool_methods.get(name)
        if not target or target.params != ["&self", *pool_arguments[name]]:
            fail("pool", f"{owner}::{method} requires ColumnPool::{name}({', '.join(pool_arguments[name])})")
            continue
        dst = pool + "::" + name
        node(dst, "method", store, "ColumnPool::" + name, target.line)
        edge(src, dst, "calls", pool_arguments[name])
        edge(dst, pool, "calls")

for entry, u in COMPOSED_CALLS:
    fail("composition", f"{entry}: composes `{u}`, which no listing offers as a factory or interface")

# 1. cycles: between crates (the IMPORTS lines and the edges' crates) and between interfaces
def find_cycles(adj):
    out, state, stack = [], {}, []
    def visit(n):
        state[n] = 1; stack.append(n)
        for m in sorted(adj.get(n, ())):
            if state.get(m) == 1: out.append(stack[stack.index(m):] + [m])
            elif m not in state: visit(m)
        stack.pop(); state[n] = 2
    sys.setrecursionlimit(10000)
    for n in sorted(adj):
        if n not in state: visit(n)
    return out

imports = {c.lib: {d.lib for d in c.deps} for c in crates}
for cyc in find_cycles(imports): fail("cycle", "crates (IMPORTS): " + " -> ".join(SHORT[x] for x in cyc))
iadj = collections.defaultdict(set)
for s, d, k, _ in EDGE_LIST:
    if k in ("calls", "extends") and NODES[s].kind != "adapter": iadj[s].add(d)
for cyc in find_cycles(iadj): fail("cycle", "interfaces: " + " -> ".join(NODES[x].label for x in cyc))
# an edge between crates against the IMPORTS line (a node may name only what its crate imports)
def closure(lib, seen=None):
    seen = seen if seen is not None else set()
    for d in imports.get(lib, ()):
        if d not in seen: seen.add(d); closure(d, seen)
    return seen
CLOSURE = {c.lib: closure(c.lib) | {c.lib} for c in crates}
for s, d, k, _ in EDGE_LIST:
    if k == "builds" and NODES[s].kind == "entry": continue
    ls, ld = NODES[s].crate.lib, NODES[d].crate.lib
    if ld not in CLOSURE[ls] and not (ls in LANG_LIBS and ld in CLOSURE["ryo_language"]):
        fail("cycle", f"{NODES[s].label} ({SHORT[ls]}) {k} {NODES[d].label} ({SHORT[ld]}), which {SHORT[ls]} does not import")

# 2. every interface implemented: a listed impl, a factory's `-> impl`, a private IMPLEMENTS line, or a subtrait's impl
implemented = {d for s, d, k, _ in EDGE_LIST if k == "implements"}
changed = True
while changed:
    changed = False
    for s, d, k, _ in EDGE_LIST:
        if k == "extends" and s in implemented and d not in implemented:
            implemented.add(d); changed = True
for tp, (c, d) in TRAIT_DEF.items():
    if NODES[tp].kind == "env": continue          # an environment is implemented by the edge's marker type
    if tp in implemented: continue
    if "sealed::Sealed" in (d.bounds or "") or d.name in ("Term",): pass
    fail("unimplemented", f"{SHORT[c.lib]}: `{d.name}` ({NODES[tp].kind}, api.txt:{d.line}) has no implementation on any listing (no impl line, no `-> impl`, no IMPLEMENTS line)")

# 4. every consumed type has a producer upstream
def expand(text, depth=0, seen=None):
    """the text of a signature with the bodies of the crate types it names, recursively (fields and variants)"""
    seen = seen if seen is not None else set()
    out = text
    if depth > 6: return out
    for cc, d in types_in(text):
        if d.path in seen: continue
        seen.add(d.path)
        inner = d.body + " " + " ".join(t for _, t in d.fields) + " " + " ".join(v + " " + p for v, p in d.variants)
        out += " " + expand(inner, depth + 1, seen)
    return out

def made_by_callee(m):
    """types a call hands back other than by its answer: an out-parameter (`&mut Vec<T>`) or a closure's argument
    (`impl FnMut(&mut ShapeKey)`, `&mut dyn FnMut(NumberedFile<'_>, ..)`)"""
    out = []
    text = " ".join(m.params) + " " + (m.gen or "") + " " + (m.where or "")
    for mm in re.finditer(r"&mut\s+Vec<", text):
        e = sw.balanced(text, mm.end() - 1)
        out += [d.path for _, d in types_in(expand(text[mm.end() - 1:e]))]
    for mm in re.finditer(r"\bFn(?:Mut|Once)?\(", text):
        e = sw.balanced(text, mm.end() - 1)
        out += [d.path for _, d in types_in(expand(text[mm.end() - 1:e]))]
    return out

def produced_types():
    prod = collections.defaultdict(set)    # type path -> libs that produce it
    for c in crates:
        for d in c.defs.values():
            if d.kind == "enum" and d.variants: prod[d.path].add(c.lib)
            if d.kind == "struct":
                inner = d.body[1:-1].strip() if d.body else ""
                if d.body.startswith("(") and all(x.strip().startswith("pub ") for x in sw.split_top(inner)) and inner: prod[d.path].add(c.lib)
                if d.body.startswith("{") and inner and inner != ".." and all(x.strip().startswith("pub ") for x in sw.split_top(inner)): prod[d.path].add(c.lib)
            if "Default" in (d.attrs or ""): prod[d.path].add(c.lib)
            for m in d.methods + d.inherent:
                for x in made_by_callee(m): prod[x].add(c.lib)
            for m in d.inherent + d.methods:
                for _, x in names_in(expand(m.ret)): prod[x.path].add(c.lib)
                if m.ret.strip() in ("Self", d.name) or re.search(r"\bSelf\b", m.ret): prod[d.path].add(c.lib)
        for mod, item in c.free:
            if isinstance(item, sw.Method):
                for _, x in names_in(expand(item.ret)): prod[x.path].add(c.lib)
        for im in c.impls:
            tn = re.match(sw.PATH_RE, im.trait).group(0).split("::")[-1] if im.trait else ""
            if tn in ("From", "TryFrom", "Default", "Clone"):
                for _, x in names_in(im.self_ty): prod[x.path].add(c.lib)
            for m in im.methods:
                for _, x in names_in(expand(m.ret)): prod[x.path].add(c.lib)
            for name, gen, ty in im.assoc:
                for _, x in names_in(ty): prod[x.path].add(c.lib)
    return prod
PRODUCED = produced_types()
callers = collections.defaultdict(set)
for s, d, k, _ in EDGE_LIST:
    if k in ("calls", "builds"): callers[d].add(NODES[s].crate.lib)
def consumed_by(nid):
    """the crate types a node's methods take"""
    if nid in TRAIT_DEF:
        c, d = TRAIT_DEF[nid]
        return c, [(m, " ".join(m.params)) for m in d.methods]
    if nid in FACTORY:
        c, m, _ = FACTORY[nid]
        return c, [(m, " ".join(m.params))]
    return None, []
for nid in NODES:
    c, ms = consumed_by(nid)
    if c is None: continue
    for m, text in ms:
        for tc, t in types_in(text):
            libs = PRODUCED.get(t.path, set())
            if not libs and tc.lib not in (callers[nid] or {c.lib}):
                fail("no producer", f"{SHORT[c.lib]}: `{NODES[nid].label}::{m.name}` takes `{t.name}` ({SHORT[tc.lib]}), which nothing listed makes (no public fields, no variants, no constructor, no call answers it)")
                continue
            # the caller must be able to make it: a public producer in a crate a caller imports, or the defining crate
            # itself being a caller (its private code makes it); with no caller, the implementer's crate
            up = callers[nid] or {c.lib}
            if not any(l in CLOSURE.get(u, set()) for l in libs for u in up) and tc.lib not in up:
                fail("no producer", f"{SHORT[c.lib]}: `{NODES[nid].label}::{m.name}` takes `{t.name}` ({SHORT[tc.lib]}), made only in {sorted(SHORT[l] for l in libs) or 'nothing public'}, which no caller ({sorted(SHORT[u] for u in up)}) can reach")

# 5. hot data stays in the store (PATTERN.md section 8; gate-nocopy.md)
HOT_HOME = {"ryo_table", "ryo_store", "ryo_tree"}
WORKER = HOT_HOME | {"ryo_relations", "ryo_operators", "ryo_language", "ryo_screen", "ryo_execute", "ryo_cross_file", "ryo_lint"} | LANG_LIBS
HOT_NAMES = {"CellWord", "TableRead", "ColumnRead", "TableWrite", "TableFill", "Tables", "StoreFactory", "WorkerTable",
             "WorkerReader", "WorkerColumn", "WorkerWriter", "PackedTable", "Store", "FileTree", "FileTreeWriter",
             "TreeRead", "TreeWrite"}
HANDLE_RE = re.compile(r"(?<![\w:])[A-Z]\w*(?:::[A-Z]\w*)*::Table\b|<[^<>]*as\s+ryo_table::(?:Tables|StoreFactory)>::Table\b|\bryo_store::WorkerTable\b")
def cell_element(ty, aliases, seen=frozenset()):
    """Follow owning element types. A reference points at storage owned elsewhere."""
    ty = ty.strip()
    if ty.startswith(("&", "*")):
        return False
    if ty in aliases and ty not in seen:
        return cell_element(aliases[ty], aliases, seen | {ty})
    if re.fullmatch(r"(?:[\w:]+::)?CellWord", ty):
        return True
    if ty.startswith("[") and ty.endswith("]"):
        return cell_element(ty[1:-1].split(";", 1)[0], aliases, seen)
    if ty.startswith("(") and ty.endswith(")"):
        return any(cell_element(arg, aliases, seen) for arg in sw.split_top(ty[1:-1]))
    if "<" in ty and ty.endswith(">"):
        return any(cell_element(arg, aliases, seen) for arg in sw.split_top(ty.split("<", 1)[1][:-1]))
    return False


def owns_cells(text, aliases, visited=frozenset()):
    for alias in aliases.keys() - visited:
        expanded, count = re.subn(r"(?<![\w:])" + re.escape(alias) + r"\b", lambda _: aliases[alias], text)
        if count and owns_cells(expanded, aliases, visited | {alias}):
            return True
    for match in re.finditer(r"\b(?:Vec|Box|Arc|Rc|VecDeque|HashSet|HashMap|BTreeSet|BTreeMap)\s*<", text):
        end = sw.balanced(text, match.end() - 1)
        if cell_element(text[match.start():end], aliases):
            return True
    return False


cell_aliases = {}
for crate in crates:
    for _, line in crate.lines:
        alias = re.match(r"pub type ([\w:]+) = (.+)", line)
        if alias:
            cell_aliases[alias[1]] = alias[2]

# D2: the selected PlanInput is read on the worker whose Run holds both the inputs and the store.
operators = bylib["ryo_operators"]
run = resolve(operators.lib, "Run")
local_run = run and any(m.name == "run" and "&mut ryo_operators::FileBuffers<S>" in m.params
                and "&mut impl ryo_operators::PlanInputs<S>" in m.params for m in run[1].methods)
plan_input = resolve(operators.lib, "PlanInput")
input_variants = dict(plan_input[1].variants) if plan_input else {}

def has_handle_owner(c, d, m, handle):
    """Match the handle's store parameter against the receiver, scratch, or per-worker input selection."""
    if handle == "ryo_store::WorkerTable":
        return any(re.fullmatch(r"&mut ryo_store::Store(?:<.+>)?", p) for p in m.params)
    store = handle.removesuffix("::Table")
    for p in m.params:
        if p in (f"&mut {store}", f"&mut ryo_operators::FileBuffers<{store}>", f"&ryo_operators::FileBuffers<{store}>"):
            return True
        scratch = re.fullmatch(r"&mut ryo_execute::ScanScratch<(.+)>", p)
        if scratch and sw.split_top(scratch[1])[1:2] == [store]:
            return True
    if not d or not m.params or m.params[0] not in ("&self", "&mut self"):
        return False
    if (c.lib, d.name) in (("ryo_operators", "FileBuffers"), ("ryo_execute", "ScanScratch")):
        return store == "S" and "S: ryo_table::Tables" in d.gen
    if (c.lib, d.name) != ("ryo_operators", "PlanInputs") or not local_run or store != "S":
        return False
    variant = {"facts": "Relation", "hosted": "Hosted", "frontier": "Frontier",
               "observation": "Observation", "supplied": "Supplied"}.get(m.name)
    rows = "FactRows" if m.name == "facts" else "HeldRows"
    return (len(m.params) == 2 and input_variants.get(variant) == f"({m.params[1]})"
            and m.ret == f"ryo_operators::{rows}<S::Table>")

REPORT_ROOTS = []   # the types an inbound use case or an edge answers: must be plain data (findings decoded at the end)

def hot_in(text):
    return sorted({d.name for _, d in names_in(text) if d.name in HOT_NAMES and d.path.split("::")[0] in HOT_HOME})

def every_signature():
    for c in crates:
        for d in c.defs.values():
            s = sec(c, d.line)
            if s is None: continue
            for m in d.methods + d.inherent:
                if sec(c, m.line) is None: continue
                yield c, f"{d.name}::{m.name}", m, d
            fields = d.body + " " + " ".join(t for _, t in d.fields) + " " + " ".join(p for _, p in d.variants)
            if fields.strip(): yield c, d.name, None, d
        for mod, item in c.free:
            if isinstance(item, sw.Method) and sec(c, item.line) is not None:
                yield c, item.name, item, None
        for im in c.impls:
            for m in im.methods:
                if sec(c, m.line) is not None: yield c, f"{im.self_ty.split('::')[-1]}::{m.name}", m, im.self_def

def listed_fields(d):
    """Return named fields and the remaining declaration for hot-data checks."""
    fields = list(d.fields)
    body = d.body.strip()
    if d.kind == "struct" and body.startswith("{") and body.endswith("}"):
        remaining = []
        for item in sw.split_top(body[1:-1]):
            field = re.fullmatch(r"(?:pub\s+)?(\w+):\s*(.+)", item)
            if field:
                fields.append(field.groups())
            else:
                remaining.append(item)
        body = " ".join(remaining)
    elif d.kind == "struct" and body.startswith("(") and body.endswith(")"):
        for index, ty in enumerate(sw.split_top(body[1:-1])):
            fields.append((str(index), ty.removeprefix("pub ")))
        body = ""
    return fields, " ".join([body, d.gen, *(p for _, p in d.variants)])


def local_word_loan(ty, crossing):
    borrow = re.fullmatch(r"&\s*(?:'\w+\s+)?(.+)", ty.strip())
    if not borrow:
        return False
    target = borrow[1].strip()
    if crossing:
        target = target.removeprefix("mut ")
    sliced = target.startswith("[") and target.endswith("]")
    if sliced:
        target = target[1:-1].strip()
    if not TYPE_RE.fullmatch(target):
        return False
    for owner, definition in names_in(target):
        if sliced and (owner.lib, definition.name) == ("ryo_table", "CellWord"):
            return True
        if not sliced and (owner.lib, definition.name) == ("ryo_symbols", "Dictionary"):
            return True
    return False


# Only payloads carried between workers count. CrossFileSink::carry borrows source identities, table and store on the sending worker.
# Only the successfully packed representation and its file/block keys leave that worker.
worker_calls = {
    "ryo_execute": {"ScanWorkers::open", "CrossFileSink::frontier",
                    "CrossFileSink::notes", "CrossFileSink::manifest"},
    "ryo_cross_file": {"ReceiveUseCase::receive", "CrossFileUseCase::cross_file"},
    "ryo_scheduler": {"SchedulerPort::run", "SpreadUseCase::spread", "spread"},
}
crossing = set()
pending = []
for c, where, m, _ in every_signature():
    if m and (c.lib, where) == ("ryo_execute", "CrossFileSink::carry"):
        pending.extend(ty for ty in m.params if ty == "ryo_relations::FileId")
        carried = bylib["ryo_execute"].defs.get("ryo_execute::CarryTable")
        if carried:
            pending.extend(ty for name, ty in listed_fields(carried)[0] if name == "block")
    if m and (c.lib, where) == ("ryo_table", "PackTables::pack"):
        for implementation in bylib["ryo_store"].impls:
            if implementation.trait == "ryo_table::PackTables":
                pending.extend(ty for name, _, ty in implementation.assoc if name == "Packed")
    if m and where in worker_calls.get(c.lib, ()):
        pending.extend(m.params)
        if where != "ScanWorkers::open":  # open constructs its return value on the receiving worker
            pending.append(m.ret or "")
    # The owner consumes these calls' inputs locally and shares their results through FrozenScan.
    if m and (c.lib, where) in {("ryo_execute", "ScanWorkers::share"), ("ryo_programs", "Bind::bind"),
                                ("ryo_screen", "PrepareScreensUseCase::prepare_screens")}:
        pending.append(m.ret or "")
for impl in bylib["ryo_execute"].impls:
    if impl.trait and impl.trait.split("::")[-1] == "ScanWorkers":
        pending.extend(ty for name, _, ty in impl.assoc if name == "Shared")
while pending:
    payload = pending.pop()
    for alias, target in cell_aliases.items():
        if alias not in crossing and re.search(r"(?<![\w:])" + re.escape(alias) + r"\b", payload):
            crossing.add(alias)
            pending.append(target)
    for _, record in types_in(payload):
        if record.path not in crossing:
            crossing.add(record.path)
            fields, rest = listed_fields(record)
            pending.extend([rest, *(ty for _, ty in fields)])


for c, where, m, d in every_signature():
    text = sig_text(m) if m is not None else (d.body + " " + " ".join(t for _, t in d.fields) + " " + " ".join(p for _, p in d.variants) + " " + d.gen)
    if c.lib not in {"ryo_table", "ryo_store"} and owns_cells(text, cell_aliases):
        fail("hot data", f"{SHORT[c.lib]}: `{where}` names an owned list of cells outside table and store")
    checked = text
    if m is None and d.kind == "struct":
        fields, rest = listed_fields(d)
        checked = rest
        for name, ty in fields:
            if local_word_loan(ty, d.path in crossing):
                if d.path in crossing:
                    fail("hot data", f"{SHORT[c.lib]}: `{where}.{name}` carries a borrowed {ty} across workers")
            else:
                checked += " " + ty
    if c.lib not in WORKER:
        h = hot_in(checked)
        if h: fail("hot data", f"{SHORT[c.lib]}: `{where}` names {', '.join(h)}: hot data outside the worker's crates (only the store, table and tree own it; the worker's crates borrow it)")
    if m is not None and c.lib not in HOT_HOME:
        for what, signature in (("answers", m.ret or ""), ("takes", " ".join(m.params))):
            foreign = next((h[0] for h in HANDLE_RE.finditer(expand(signature))
                            if not has_handle_owner(c, d, m, h[0])), None)
            if foreign:
                fail("hot data", f"{SHORT[c.lib]}: `{where}` {what} a table handle (`{foreign}`) with no matching store or scratch beside it (cross a worker or a call only packed: `PackTables::pack`, then the coordinator's `Tables::renumber`)")
                break
# the reports an inbound use case or an edge answers are plain data
for nid, n in NODES.items():
    if n.crate.lib not in {"ryo_lint", "ryo_validate", "ryo", "ryo_cli"}: continue
    if n.kind not in ("use case", "entry"): continue
    ms = TRAIT_DEF[nid][1].methods if nid in TRAIT_DEF else [FACTORY[nid][1]] if nid in FACTORY else []
    for m in ms:
        h = hot_in(expand(m.ret or ""))
        if h or HANDLE_RE.search(expand(m.ret or "")):
            fail("hot data", f"{SHORT[n.crate.lib]}: `{n.label}::{m.name}` answers {', '.join(h) or 'a table handle'}: findings must be decoded before they leave (gate-nocopy.md)")

# 6. the path steps name calls and types that are on the listings
def method_index():
    idx = collections.defaultdict(list)    # "Owner::method" and "path::fn" -> [(crate, Method)]
    for c in crates:
        for d in c.defs.values():
            for m in d.methods + d.inherent:
                idx[f"{d.name}::{m.name}"].append((c, m)); idx[f"{d.path}::{m.name}"].append((c, m))
        for mod, item in c.free:
            if isinstance(item, sw.Method):
                idx[f"{c.lib}::{'::'.join(mod + [item.name])}"].append((c, item))
                idx["::".join(mod[-1:] + [item.name])].append((c, item))
        for im in c.impls:
            base = re.match(sw.PATH_RE, im.self_ty)
            sname = base.group(0).split("::")[-1] if base else ""
            tname = re.match(sw.PATH_RE, im.trait).group(0).split("::")[-1] if im.trait else ""
            for m in im.methods:
                idx[f"{sname}::{m.name}"].append((c, m))
                if tname: idx[f"{tname}::{m.name}"].append((c, m))
            conv = re.search(r"\b(From|TryFrom)<(.*)>$", im.trait or "")
            if conv:   # a conversion the listing names by its impl line: `X::from(A)`, `X::try_from(A)`
                name = "from" if conv.group(1) == "From" else "try_from"
                pseudo = sw.Method(name, "", [conv.group(2)], im.self_ty, "")
                idx[f"{sname}::{name}"].append((c, pseudo))
                for alias_c in crates:   # the SDK's re-exported name (`ryo::linter::RuleId`)
                    for mod, target, alias in alias_c.uses:
                        if target.split("::")[-1] == sname: idx[f"{alias or sname}::{name}"].append((c, pseudo))
    return idx
MIDX = method_index()
IMPL_OF = collections.defaultdict(set)   # a type's short name -> the interfaces it implements (a concrete in a generic's place)
for c, im, t, a in IMPLS: IMPL_OF[a.split("::")[-1]].add(t.split("::")[-1])
probe_code = re.sub(r"//[^\n]*|/\*.*?\*/", "", paths.PROBE, flags=re.S)
probe_functions = {match[1]: match[0] for match in re.finditer(
    r"^pub fn (\w+)\b.*?^\}", probe_code, re.M | re.S)}
STEP_FAILS = 0
for pname, p in paths.PATHS.items():
    calls = [step["call"] for step in p["steps"]]
    if "ScanWorkers::share" in calls:
        order = ["ScanWorkers::share", "Bind::bind", "PrepareScreensUseCase::prepare_screens", "SchedulerPort::run",
                 "ScanWorkers::open", "ryo_operators::run::service::open", "ScanUseCase::scan", "Run::run",
                 "ReceiveUseCase::receive", "ScanScratch::close"]
        if [call for call in calls if call in order] != order:
            fail("path", f"path {pname}: shared preparation, worker scan or close is out of order")
        handoff = p["steps"][calls.index("ScanWorkers::share")]["type"]
        fields = set(re.search(r"ScanInputs \{([^}]*)", handoff)[1].replace(",", " ").split())
        actual = set(re.findall(r"\bpub (\w+):", bylib["ryo_execute"].byname["ScanInputs"][0].body))
        if fields != actual:
            fail("path", f"path {pname}: ScanInputs fields {fields} differ from listing {actual}")
    for i, st in enumerate(p["steps"], 1):
        call = st["call"]
        if call.startswith("(") or call == "-": continue
        key = re.sub(r"\(.*$", "", call).strip()
        body = probe_code
        if call == "Linter::instrumented":
            body = probe_functions.get("b_bench", "")
        elif pname == "c" and call in {"Linter::new", "Linter::lint", "RuleId::try_from", "Glob::try_from"}:
            body = probe_functions.get("c_tm_check", "")
        method = key.split("::")[-1]
        if not re.search(r"(?:\.|::)" + re.escape(method) + r"\s*\(", body):
            fail("path", f"path {pname} step {i}: `{call}` is not called in the composition probe (checks/dataflow_paths.py PROBE)")
        hits = MIDX.get(key, [])
        if not hits:
            fail("path", f"path {pname} step {i}: `{call}` is on no listing"); continue
        idents = set()
        carried = re.sub(r"\s\([^()]*(?:\([^()]*\)[^()]*)*\)", "", st["type"])   # a parenthesis is prose, not the carried type
        for tick in re.findall(r"`([^`]+)`", carried):
            idents |= {w for w in re.findall(r"(?<![:\w])([A-Z][A-Za-z0-9]*)\b(?!::[a-z])", tick)}
        texts = " ".join(sig_text(m) + " " + expand(sig_text(m)) for _, m in hits)
        for _, t in traits_in(texts):   # a bound's own bounds: an environment's collaborators, an associated type's traits
            texts += " " + " ".join(b + " " + w for _, _, b, w in t.assoc) + " " + (t.bounds or "")
        named = set(re.findall(r"\b[A-Z][A-Za-z0-9]*\b", texts))
        for ident in sorted(idents):
            if ident in named or ident == key.split("::")[0] or IMPL_OF.get(ident, set()) & named: continue
            if not re.search(r"\b" + re.escape(ident) + r"\b", texts):
                fail("path", f"path {pname} step {i}: `{call}` does not carry `{ident}` on its listing")

# Unit services have no constructor function. The composing entries select their Default implementations.
for entry in ("ryo::linter::Linter::instrumented", "ryo_cli::resources::run"):
    for concept in ("Catalog", "Description", "Terms", "Cells"):
        service = resolve("ryo_relations", concept + "Service")
        interface = resolve("ryo_relations", concept)
        if (entry not in NODES or not service or not interface or
                (service[1].path, interface[1].path, "implements", ()) not in EDGE_LIST):
            fail("composition", f"{entry} needs the listed {concept}Service implementation")
        else:
            edge(entry, service[1].path, "builds", ["unit service"])

# Require both private implementations supplied by the CLI's rows composition.
for contract in ("ryo_lint::QueryHeadingsPort", "ryo_screen::inbound::use_cases::prepare_screens::use_case::PrepareScreensEnv"):
    if contract not in PRIVATE_IMPLS["ryo_cli"]:
        fail("composition", f"CLI rows composition lacks its implementation of {contract}")

# SDK marker types are private. Use the listing's composition declaration and its compiled fit witness.
sdk = bylib["ryo"]
sdk_fit = open(os.path.join(ROOT, sdk.folder, "tests", "fit.rs")).read()
for n, line in enumerate(open(sdk.listing), 1):
    if not line.startswith("#") or sec(sdk, n) is None:
        continue
    for marker, env in re.findall(r"\b(Sdk\w+) implements (\w+Env)\b", line):
        impl = re.search(r"\bimpl<[^\n]+?>\s+(ryo_\w+::[\w:]+::" + env + r") for " + marker + r"<", sdk_fit)
        if not impl or impl[1] not in TRAIT_DEF:
            fail("composition", f"{marker} implements {env} in the listing but lacks its fit witness")
            continue
        src = f"ryo::{marker}"
        node(src, "adapter", sdk, marker, n)
        edge(src, impl[1], "implements")

# Image and profiler mains have move rows rather than public Rust signatures.
image_owner = GraphOwner("lint_images", "benchmarks")
profiler_owner = GraphOwner("profiler", "tools/profiler")
graph_crates = [*crates, instrumentation_owner, image_owner, profiler_owner]
profile_bins = {
    "ryo-profile": ("tools/profiler/src/main.rs", ("clock", "counts", "trace", "hardware", "instructions",
                                                   "samples", "run_counters", "on")),
    "ryo-profile-alloc": ("tools/profiler/src/bin/ryo_profile_alloc/composition.rs", ("allocations", "heap_snapshot")),
}
for binary in ("vec_metered", "vec_ts_metered", "vec_rust_metered"):
    profile_bins[binary] = (f"crates/ryo/benchmarks/lint_images/bin/{binary}.rs", ("on",))
for binary, (dest, factories) in profile_bins.items():
    image = binary.startswith("vec")
    owner = image_owner if image else profiler_owner
    SHORT[owner.lib] = owner.lib
    moves = "benchmarks" if image else "outbound/profile"
    rows = [line.rstrip().split("\t") for line in open(os.path.join(ROOT, moves, "moves.tsv"))]
    evidence = " ".join(row[5] for row in rows if len(row) == 6 and row[3] == dest)
    src = owner.lib + "::" + binary
    node(src, "entry", owner, binary)
    for name in factories:
        dst = "ryo_profile::outbound::instruments::factory::" + name
        if dst not in FACTORY or not re.search(r"\b" + name + r"\b", evidence):
            fail("composition", f"{binary}: {dest} or its listed factory::{name} is missing")
        else:
            edge(src, dst, "builds")

# Check reachability after the profiler and image composition roots have contributed their edges.
adj = collections.defaultdict(set)
for src, dst, kind, _ in EDGE_LIST:
    adj[src].add(dst)
    if kind == "implements":
        adj[dst].add(src)

def reachable(entries):
    reached = set()
    todo = list(entries)
    while todo:
        current = todo.pop()
        if current not in reached:
            reached.add(current)
            todo.extend(adj[current])
    return reached

product_entries = [name for name, n in NODES.items() if n.kind == "entry" and n.crate in crates]
product_paths = reachable(product_entries)
all_paths = reachable(name for name, n in NODES.items() if n.kind == "entry")
for name, n in NODES.items():
    if n.kind not in ("use case", "interface", "port"):
        continue
    paths_for_item = product_paths if n.kind == "use case" else all_paths
    if name not in paths_for_item:
        required_entry = "SDK or CLI" if n.kind == "use case" else "product, profiler or benchmark image"
        fail("unreached", f"{SHORT[n.crate.lib]}: `{n.label}` ({n.kind}, api.txt:{n.line}) has no path from a {required_entry} entry")

# Compare the graph that will be rendered with the listing-backed hand-offs.
connections = {(src, dst, kind) for src, dst, kind, _ in EDGE_LIST}
required = {("ryo_cli::resources::run", "ryo_python::linked", "builds")}
if ("ryo_language (private)", "ryo_language::ExpectedRow", "calls") in connections:
    fail("composition", "language production wiring reaches the removed test helper ExpectedRow")
for marker, concept in (("SdkSyntax", "Syntax"), ("SdkCheck", "Check")):
    required.add(("ryo::" + marker, f"ryo_ryoql::{concept.lower()}::service::{concept}Env", "implements"))
for lib in LANG_LIBS:
    required.add((lib + " (private)", "ryo_language::walk::concepts::numbered::interface::LanguageRegistration", "calls"))
for lib in EDGES:
    if not any(kind == "implements" and NODES[src].crate.lib == lib and dst == "ryo_language::walk::concepts::numbered::interface::LanguageRegistration"
               for src, dst, kind in connections):
        fail("composition", f"{lib}: no listed LanguageRegistration implementation for the production link entry")
for (owner, method), calls in pool_calls.items():
    for name in calls:
        required.add((f"ryo_store::{owner}::{method}", pool + "::" + name, "calls"))
population = "ryo_cross_file::inbound::use_cases::project_population::use_case::ProjectPopulationUseCaseImpl"
for name in ("Catalog", "Description"):
    required.add((population, f"ryo_relations::{name.lower()}::interface::{name}", "calls"))
for src, dst, kind in sorted(required - connections):
    fail("composition", f"missing {kind} edge from {src} to {dst}")
for src, dst, kind in connections:
    if kind == "calls" and ((src == "ryo_store::WorkerReader" and (dst == pool or dst.startswith(pool + "::")))
                            or (src.endswith("::ReceiveUseCaseImpl") and dst == "ryo_table::table::interface::Tables")):
        fail("composition", f"unwarranted {src} call to {dst}")

# ------------------------------------------------------------------ outputs
def dedup_edges():
    out = collections.OrderedDict()
    for s, d, k, ps in EDGE_LIST:
        key = (s, d, k)
        if key not in out: out[key] = []
        for p in ps:
            if p not in out[key]: out[key].append(p)
    return out
EDGES_D = dedup_edges()

def short_type(p): return p.split("::")[-1]
def passes_of(dst):
    """the crate types on the callee's signatures: what flows on a call into it"""
    if dst in TRAIT_DEF:
        c, d = TRAIT_DEF[dst]
        ts = []
        for m in d.methods:
            for _, x in types_in(sig_text(m)):
                if x.name not in ts: ts.append(x.name)
        return ts
    return []

NS_ORDER = ["benchmarks", "tools", "edges", "inbound", "application", "outbound", "languages", "domain"]
def mid(nid): return "n" + format(abs(hash(nid)) % (10 ** 10), "d")
IDS = {nid: f"n{i}" for i, nid in enumerate(sorted(NODES))}
SHAPE = {"use case": "box", "interface": "box", "port": "component", "env": "hexagon", "factory": "ellipse",
         "method": "box", "entry": "doubleoctagon", "adapter": "note", "value": "note"}
def write_dot(path):
    out = ["digraph dataflow {", '  rankdir=LR; node [fontname="Helvetica", fontsize=10]; edge [fontname="Helvetica", fontsize=8];']
    for ns in NS_ORDER:
        libs = [c.lib for c in graph_crates if NAMESPACE(c) == ns]
        out.append(f'  subgraph "cluster_{ns}" {{ label="{ns}";')
        for lib in libs:
            members = [n for n in NODES.values() if n.crate.lib == lib]
            if not members: continue
            out.append(f'    subgraph "cluster_{lib}" {{ label="{SHORT[lib]}";')
            for n in sorted(members, key=lambda x: x.id):
                out.append(f'      {IDS[n.id]} [label="{n.label}\\n<{n.kind}>", shape={SHAPE[n.kind]}, tooltip="{n.id}"];')
            out.append("    }")
        out.append("  }")
    for (s, d, k), ps in EDGES_D.items():
        lab = k
        if k == "calls":
            pt = passes_of(d)[:4]
            if pt: lab += "\\npasses " + ", ".join(pt) + (" .." if len(passes_of(d)) > 4 else "")
        style = {"implements": "dashed", "builds": "bold", "extends": "dotted"}.get(k, "solid")
        out.append(f'  {IDS[s]} -> {IDS[d]} [label="{lab}", style={style}];')
    out.append("}")
    open(path, "w").write("\n".join(out) + "\n")

def mermaid(keep=None, crate_level=False):
    lines = ["flowchart LR"]
    if crate_level:
        cedges = collections.Counter()
        for (s, d, k), _ in EDGES_D.items():
            a, b = NODES[s].crate.lib, NODES[d].crate.lib
            if a != b and k in ("calls", "implements", "builds"): cedges[(a, b, k)] += 1
        for ns in NS_ORDER:
            libs = [c.lib for c in graph_crates if NAMESPACE(c) == ns and (ns != "languages" or c.lib == "ryo_python")]
            lines.append(f"  subgraph {ns}")
            for lib in libs:
                lab = SHORT[lib] if lib != "ryo_python" else "python (one of nine)"
                lines.append(f'    {lib}["{lab}"]')
            lines.append("  end")
        for (a, b, k), n in sorted(cedges.items()):
            if (a in LANG_LIBS and a != "ryo_python") or (b in LANG_LIBS and b != "ryo_python"): continue
            arrow = {"calls": "-->", "implements": "-.->", "builds": "==>"}[k]
            lines.append(f'  {a} {arrow}|{k} {n}| {b}')
        return "\n".join(lines)
    shown = {nid for nid in NODES if keep is None or keep(NODES[nid])}
    for ns in NS_ORDER:
        libs = [c.lib for c in graph_crates if NAMESPACE(c) == ns]
        body = []
        for lib in libs:
            members = [n for n in NODES.values() if n.crate.lib == lib and n.id in shown]
            if not members: continue
            body.append(f'    subgraph {lib}["{SHORT[lib]}"]')
            for n in sorted(members, key=lambda x: x.id):
                l, r = {"use case": ("[", "]"), "interface": ("[", "]"), "port": ("[/", "/]"), "env": ("{{", "}}"),
                        "method": ("[", "]"), "factory": ("([", "])"), "entry": ("[[", "]]"), "adapter": ("[(", ")]"), "value": ("[(", ")]")}[n.kind]
                body.append(f'      {IDS[n.id]}{l}"{n.label}"{r}')
            body.append("    end")
        if body:
            lines.append(f"  subgraph {ns}"); lines += body; lines.append("  end")
    for (s, d, k), ps in EDGES_D.items():
        if s not in shown or d not in shown: continue
        arrow = {"calls": "-->", "implements": "-.->", "builds": "==>", "extends": "-.-"}[k]
        lab = k
        if k == "calls":
            pt = passes_of(d)[:3]
            if pt: lab = "passes " + ", ".join(pt)
        lines.append(f'  {IDS[s]} {arrow}|"{lab}"| {IDS[d]}')
    return "\n".join(lines)

def path_table(p):
    rows = ["| # | from | to | call | type | once per | hand-off |", "|---|---|---|---|---|---|---|"]
    for i, st in enumerate(p["steps"], 1):
        rows.append(f"| {i} | {st['from']} | {st['to']} | `{st['call']}` | {st['type']} | {st['once']} | {st['own']} |")
    return "\n".join(rows)

def write_md(path, counts):
    """dataflow.md in templates/spec.md's sections (0 Beads .. 11 Open); sections 0 to 4 are paths.MD_HEAD."""
    keep = lambda n: n.kind in ("use case", "port", "env", "entry") and n.crate.lib not in LANG_LIBS
    kinds = ["pool", "composition", "cycle", "unimplemented", "unreached", "no producer", "hot data", "path"]
    parts = [paths.MD_HEAD.strip(), "",
             "## 5. Contract", "",
             "### 5.1 Use cases (what the crate offers)", "", "None: the DAG below shows every crate's.", "",
             "### 5.2 Ports (what the crate needs or implements)", "", "None: the DAG below shows every crate's.", "",
             "### 5.3 Factories (how an edge builds it)", "", "None: the paths of section 7 name each edge's.", "",
             "### 5.4 Key types: the interface DAG", "",
             f"Generated by `checks/dataflow.py` from the {len(crates)} crates' api.txt listings: {counts}. The full interface graph "
             "(every use case, port, environment, factory and adapter, each `calls` edge labelled with the types it passes) is "
             "`dataflow.dot` and `dataflow.mmd`. Below, first the crates (each arrow counts the interface edges between two crates), "
             "then the use cases, ports and environments of the engine crates with the calls between them.",
             "", "#### 5.4a Crates", "", "```mermaid", mermaid(crate_level=True), "```", "",
             "#### 5.4b Use cases, ports and environments", "",
             "Square: use case or domain interface; slanted: port; hexagon: environment; double: an edge's entry. "
             "A label names the first types the call passes.", "",
             "```mermaid", mermaid(keep=keep), "```", "",
             "## 6. Requirements", "",
             "| ID | Requirement | Verified by |", "|---|---|---|",
             "| REQ-FLOW-01 | Every edge composition MUST name only listed factories and interfaces. | `dataflow.py` composition |",
             "| REQ-FLOW-02 | The interface graph MUST have no cycle. | `dataflow.py` cycle |",
             "| REQ-FLOW-03 | Every interface MUST be implemented by some listing. | `dataflow.py` unimplemented |",
             "| REQ-FLOW-04 | Every use case MUST be reached from the SDK or the command line. | `dataflow.py` unreached |",
             "| REQ-FLOW-05 | Every type a call takes MUST be made by some caller. | `dataflow.py` no producer |",
             "| REQ-FLOW-06 | Hot data MUST NOT leave the store outside the named points of gate-nocopy.md. | `dataflow.py` hot data |",
             "| REQ-FLOW-07 | Every path row's call and type MUST match the listings and appear in the probe. | `dataflow.py` path; the probe type-checks cold with `-D warnings` |",
             "", "### 6.1 Checks (this run)", "", "| check | result |", "|---|---|"]
    for k in kinds:
        n = sum(1 for kk, _ in FAILS if kk == k)
        parts.append(f"| {k} | {'pass' if n == 0 else str(n) + ' failures'} |")
    parts += ["", "## 7. Behaviour", "",
              "```gherkin", "Feature: The data-flow proof", "",
              "  Scenario: A hand-off a listing cannot carry",
              "    Given a path row whose call or type is not on the listings",
              "    When dataflow.py runs",
              "    Then it reports a path failure and exits 1", "",
              "  Scenario: Hot data leaves the store",
              "    Given a use case whose answer carries a table handle out of its store",
              "    When dataflow.py runs",
              "    Then it reports a hot data failure naming the method", "```", ""]
    for n_, (key, title) in enumerate((("a", "Path (a)"), ("b", "Path (b)"), ("c", "Path (c)")), 1):
        p = paths.PATHS[key]
        parts += [f"### 7.{n_} {title}: {p['title']}", "", p["intro"].strip(), "", path_table(p), ""]
        if p.get("notes"): parts += [p["notes"].strip(), ""]
    parts += ["## 8. Performance", "", "None: the gate pages hold the figures (gate-outcome.md, gate-nocopy.md).", "",
              "## 9. Dependency injection and measurement", "", "None: the compositions of section 7 inject every collaborator through `new`.", "",
              paths.MD_TAIL.strip(), "", "| # | where | defect | found by | fix | |", "|---|---|---|---|---|---|"]
    for d in paths.DEFECTS:
        parts.append("| " + " | ".join(x.replace("|", "\\|") for x in d) + " |")
    parts += ["", "## 11. Open items and not checked", ""]
    if FAILS:
        parts += ["| Item | Owner | Why it is open |", "|---|---|---|"] + [f"| {k}: {t.replace('|', chr(92) + '|')} | contracts | a failing check |" for k, t in FAILS]
    else:
        parts += ["| Item | Owner | Why it is open |", "|---|---|---|", "| None. | | |"]
    # This is a generated spec. Carry the same closing review section as the other shared contracts.
    with open(os.path.join(ROOT, "templates", "spec.md"), encoding="utf-8") as template:
        checklist = template.read().split("## QA checklist\n", 1)[1]
    checklist = "\n".join(line for line in checklist.splitlines() if not line.startswith("<!--"))
    parts.extend(["", "## QA checklist", checklist.replace("(../REVIEW-CHECKLIST.md", "(REVIEW-CHECKLIST.md")
                  .replace("(../QA-DOCS.md", "(QA-DOCS.md").rstrip()])
    import textwrap
    out, code = [], False
    for line in "\n".join(parts).split("\n"):   # prose wrapped at 120 (markdownlint MD013); tables and code kept whole
        if line.startswith("```"): code = not code
        if code or len(line) <= 120 or line.startswith(("|", "#", "```")): out.append(line); continue
        out += textwrap.wrap(line, width=120, break_long_words=False, break_on_hyphens=False)
    open(path, "w").write("\n".join(out) + "\n")

kinds = collections.Counter(n.kind for n in NODES.values())
ekinds = collections.Counter(k for (_, _, k) in EDGES_D)
counts = (", ".join(f"{v} {k}{'s' if v != 1 else ''}" for k, v in sorted(kinds.items())) + "; " +
          ", ".join(f"{v} {k}" for k, v in sorted(ekinds.items())) + " edges")
write_dot(os.path.join(ROOT, "dataflow.dot"))
open(os.path.join(ROOT, "dataflow.mmd"), "w").write(mermaid() + "\n")
write_md(os.path.join(ROOT, "dataflow.md"), counts)
for k, t in FAILS: print(f"{k}: {t}")
print(f"dataflow: {len(NODES)} nodes ({counts}); {len(FAILS)} failures", file=sys.stderr)
sys.exit(1 if FAILS else 0)
