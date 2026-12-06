#!/usr/bin/env python3
"""check-di.py [CONTRACTS_DIR]: review check C2 (REVIEW-CHECKLIST.md; bead ryo-fmx3.1.13.23.4.133; PATTERN.md rule 3,
section 7). Per-worker state (the worker's store) is made from an injected factory into the worker's scratch, never
passed per method. Prints one line per method signature that takes or returns the worker's store or a store type, and
nothing when every listing is clean (exit 1 on a failure, 0 when clean).

Read: every `pub fn` line of the USE CASES and PORTS sections of every api.txt (the tag after two spaces and `[`, `--`
or `@` is dropped, as check-plain.py does). A method (it has a `self` receiver) fails when:
- it declares a store type parameter: `<S: ..Tables>`, `impl ..Tables`, `where S: ..Tables`;
- a parameter or its return is the store, by value or by reference: a type parameter bounded by `Tables` (the owner's
  declaration's, else any so bounded in that listing), `Self::Store`, `<.. as StoreFactory>::Store`, `ryo_store::Store`,
  `impl ..Tables` (`S::Table`, a table handle, and a type generic over the store, `ScanScratch<'_, S>`, are not the
  store);
- a parameter or its return names a store factory: `StoreFactory`, `ryo_store::Stores`.
Not read: the store's own contract and its implementation (methods of `Tables`, `StoreFactory`, `ryo_store::Store`,
`ryo_store::Stores`), whose receiver is the store. A constructor (no `self`: `new` or a factory function) may take a
store factory; it fails only when it takes a worker store itself (per-worker state not made from a factory), and that
is read in every section, FACTORIES included."""
import glob, os, re, sys

ROOT = sys.argv[1] if len(sys.argv) > 1 else os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
STORE_OWNERS = {"Tables", "StoreFactory", "Store", "Stores"}
STORE = re.compile(r"^(STORE_PARAM|Self::Store|<[^<>]*\bas\s+(?:ryo_table::)?StoreFactory>::Store|(?:E|F)::Store|"
                   r"(?:ryo_store::)?Store|impl\s+(?:ryo_table::)?Tables\b.*)$")
FACTORY = re.compile(r"\bStoreFactory\b|\bryo_store::Stores\b")
GENERIC_STORE = re.compile(r"\b[A-Z][A-Za-z0-9]*\s*:\s*(?:[A-Za-z_:]+::)?Tables\b")
SECTIONS = {"USE CASES", "PORTS"}


def strip(line):
    body = line.rstrip("\n")
    for sep in ("  [", "  -- ", "  @"):
        i = body.find(sep)
        if i >= 0:
            body = body[:i]
    return body.rstrip()


def split_top(s, sep=","):
    out, depth, cur = [], 0, ""
    for ch in s:
        if ch in "<([{": depth += 1
        elif ch in ">)]}": depth -= 1
        if ch == sep and depth == 0:
            out.append(cur); cur = ""
        else:
            cur += ch
    if cur.strip():
        out.append(cur)
    return [x.strip() for x in out]


def match_close(s, i, open_ch, close_ch):
    depth = 0
    for j in range(i, len(s)):
        if s[j] == open_ch: depth += 1
        elif s[j] == close_ch:
            depth -= 1
            if depth == 0:
                return j
    return len(s) - 1


def parse_fn(body):
    """(owner, method, generics, params, ret, where) of a `pub fn a::b::Owner::method<..>(..) -> R where ..` line."""
    m = re.match(r"^pub(?:\([a-z ]+\))?\s+(?:const\s+|unsafe\s+)*fn\s+([A-Za-z0-9_:]+)", body)
    if not m:
        return None
    path = m.group(1).split("::")
    method, owner = path[-1], (path[-2] if len(path) > 1 else "")
    i = m.end()
    generics = ""
    if i < len(body) and body[i] == "<":
        j = match_close(body, i, "<", ">")
        generics, i = body[i + 1:j], j + 1
    if i >= len(body) or body[i] != "(":
        return None
    j = match_close(body, i, "(", ")")
    params = split_top(body[i + 1:j])
    rest = body[j + 1:].strip()
    ret, where = "", ""
    if rest.startswith("->"):
        rest = rest[2:].strip()
        k = re.search(r"\swhere\s", " " + rest)
        ret, where = (rest[:k.start() - 1].strip(), rest[k.end() - 1:]) if k else (rest, "")
    elif rest.startswith("where"):
        where = rest[5:]
    return owner, method, generics, params, ret, where


def bare(t):
    t = re.sub(r"^[A-Za-z_][A-Za-z0-9_]*\s*:\s*(?!:)", "", t.strip())  # `name: Type`
    t = re.sub(r"^&\s*('[a-z_]+\s+)?(mut\s+)?", "", t)
    return re.sub(r"^mut\s+", "", t).strip()


def store_params(lines):
    """owner -> the type parameters its declaration bounds by `Tables` (`pub struct a::Owner<S: ryo_table::Tables>`,
    `pub trait a::Owner<S: ryo_table::Tables>`); "*" -> the parameters bound so anywhere in the listing."""
    found = {"*": set()}
    for line in lines:
        body = strip(line)
        m = re.match(r"^pub(?:\([a-z ]+\))?\s+(?:struct|trait|enum|type)\s+[A-Za-z0-9_:]*?([A-Za-z0-9_]+)<", body)
        for g in re.finditer(r"\b([A-Z][A-Za-z0-9]*)\s*:\s*(?:[A-Za-z_:]+::)?Tables\b", body):
            found["*"].add(g.group(1))
            if m:
                found.setdefault(m.group(1), set()).add(g.group(1))
    return found


def is_store(t, params):
    t = bare(t)
    if t in params:
        return True
    return t != "STORE_PARAM" and STORE.match(t) is not None


def service_constructors(lines):
    """A service may open the worker record declared by its own concept."""
    result = set()
    for line in lines:
        if line.startswith("# NO LONGER PUBLIC"):
            break
        record = re.match(r"^pub struct (\w+)::((?:\w+::)+)types::(\w+)<\w+: (?:\w+::)*Tables>", line)
        if record:
            crate, concept, name = record.groups()
            result.add((f"{crate}::{concept}service::open", f"{crate}::{name}"))
    return result


def check(path, rel, out):
    section = None
    lines = open(path).read().split("\n")
    bound = store_params(lines)
    constructors = service_constructors(lines)
    values = {m[1] for line in lines if (m := re.match(r"^pub struct (?:\w+::)*(\w+)", line))}
    for n, line in enumerate(lines, 1):
        if line.startswith("# "):
            head = line[2:].strip()
            if head in ("USE CASES", "NO LONGER PUBLIC") or head.startswith(("PORTS", "FACTORIES")):
                section = head.split(" (", 1)[0]
            continue
        if section is None or section == "NO LONGER PUBLIC":
            continue
        body = strip(line)
        f = parse_fn(body)
        if not f:
            continue
        owner, method, generics, params, ret, where = f
        if owner in STORE_OWNERS:
            continue
        receiver = bool(params) and re.match(r"^(&\s*('[a-z_]+\s+)?(mut\s+)?)?(mut\s+)?self\b", params[0]) is not None
        name = f"{owner}::{method}"
        # the owner's own `Tables`-bound parameters, else the listing's (lines of a value or trait not declared here)
        params_s = bound.get(owner, bound["*"]) | set(re.findall(r"\b([A-Z][A-Za-z0-9]*)\s*:\s*(?:[A-Za-z_:]+::)?Tables\b", generics))
        value_constructor = owner in values and method == "open" and ret == "Self"
        if owner == "service" and method == "open":
            function = re.match(r"^pub fn ([\w:]+)", body)
            returned = re.fullmatch(r"([\w:]+)<(\w+)>", ret)
            if function and returned:
                bound_store = rf"\b{returned[2]}:\s*(?:\w+::)*Tables\b"
                value_constructor = ((function[1], returned[1]) in constructors
                                     and re.search(bound_store, generics + " " + where) is not None)
        if not receiver and (method == "new" or value_constructor or (section == "FACTORIES" and owner[:1].islower())):
            for p in params:
                if is_store(p, params_s) and not FACTORY.search(p):
                    out.append(f"{rel}:{n}: constructor {name} takes a worker store ({p}), not a store factory")
            continue
        if receiver and section not in SECTIONS:
            continue
        if (receiver or owner[:1].isupper()) and (GENERIC_STORE.search(generics) or GENERIC_STORE.search(where) or re.search(r"impl\s+(?:ryo_table::)?Tables\b", generics)):
            out.append(f"{rel}:{n}: {name} declares a store type parameter (<{generics}>{' where ' + where if where else ''})")
        for p in (params[1:] if receiver else params):
            if is_store(p, params_s):
                out.append(f"{rel}:{n}: {name} takes the worker's store ({p})")
            elif FACTORY.search(p):
                out.append(f"{rel}:{n}: {name} takes a store factory ({p}); inject it through `new`")
        if ret:
            if is_store(ret, params_s):
                out.append(f"{rel}:{n}: {name} returns the worker's store ({ret})")
            elif FACTORY.search(ret):
                out.append(f"{rel}:{n}: {name} returns a store factory ({ret})")


def main():
    out = []
    for path in sorted(glob.glob(os.path.join(ROOT, "**", "api.txt"), recursive=True)):
        rel = os.path.relpath(path, ROOT)
        if rel.startswith("di-prototype/"):
            continue
        check(path, rel, out)
    for line in out:
        print(line)
    return 1 if out else 0


if __name__ == "__main__":
    sys.exit(main())
