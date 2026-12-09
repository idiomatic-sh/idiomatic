#!/usr/bin/env python3
"""check-plain.py [CONTRACTS_DIR]: prints one line per bare primitive (str, String, the integers, the floats, bool, char,
a tuple, &[u8]) and every `Option<..>` in any public signature or field of any api.txt: owner, 28 Nov, "no public
contracts have plain types" and "optional is moronic" (the Option check added 28 Nov, bead ryo-fmx3.1.13.23.4.114).
Checks the public part of each listing, excluding comments and trailing annotations. Opaque scalar conversions and
their const constructors follow M1.5–10, M1.80–81 and M2.113. Public tuple fields are checked too.
The unit type `()` is not a tuple. Exits 0 when every listing is clean."""
import os, re, sys
ROOT = sys.argv[1] if len(sys.argv) > 1 else os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PRIM = re.compile(r"(?<![A-Za-z0-9_:])(str|String|bool|char|u8|u16|u32|u64|u128|usize|i8|i16|i32|i64|i128|isize|f32|f64)(?![A-Za-z0-9_]|::)")
ITEM = re.compile(r"^(pub(\([a-z ]+\))? |impl)")
OPTION = re.compile(r"(?<![A-Za-z0-9_])(?:(?:core|std)::option::)?Option\b")

def strip(line):
    body = line.rstrip("\n")
    for sep in ("  [", "  -- ", "  @"):
        i = body.find(sep)
        if i >= 0: body = body[:i]
    return body.rstrip()

def skip_parens(s, i):
    """s[i] == '('; return the index after its matching ')'."""
    depth = 0
    for j in range(i, len(s)):
        if s[j] == "(": depth += 1
        elif s[j] == ")":
            depth -= 1
            if depth == 0: return j + 1
    return len(s)

def tuples(body):
    """Bare tuples: a '(' that does not open a parameter list, a tuple struct or variant payload, a fn/Fn signature,
    or a call-like item form; and whose content is not empty."""
    found = []
    structural = set()
    # the first '(' after the item path opens a parameter list (fn), a tuple payload (struct/variant) or a macro form
    m = re.match(r"^pub(\([a-z ]+\))? ((fn|struct|enum|macro|const fn|unsafe fn) )?", body)
    if m:
        depth, k = 0, m.end()
        while k < len(body):
            ch = body[k]
            if ch == "<": depth += 1
            elif ch == ">" and body[k - 1] != "-": depth -= 1
            elif ch == "(" and depth == 0: structural.add(k); break
            elif ch in " {" and depth == 0: break
            k += 1
    for k in re.finditer(r"(?<![A-Za-z0-9_])(fn|Fn|FnMut|FnOnce)\s*\(", body):
        structural.add(k.end() - 1)
    i = 0
    while i < len(body):
        if body[i] == "(":
            j = skip_parens(body, i)
            inner = body[i + 1:j - 1].strip()
            if i not in structural and inner and not re.match(r"^pub\b", inner):
                # `(T)` with no top-level comma is a parenthesised type, not a tuple; `(T,)` is a one-tuple
                depth, comma = 0, False
                for ch in inner:
                    if ch in "<([{": depth += 1
                    elif ch in ">)]}": depth -= 1
                    elif ch == "," and depth == 0: comma = True
                if comma: found.append("(" + inner + ")")
            i += 1
            continue
        i += 1
    return found

PATH = r"(?:\w+::)*[A-Z]\w*"
INTEGER = r"(?:u8|u16|u32|u64|usize|i64)"
RAW = rf"(?:{INTEGER}|f64|String|bool|char|&'\w+ (?:str|\[u8\]))"
FROM = re.compile(r"impl(?:<'\w+>)? (?:core::convert::|std::convert::)?From<(.+)> for (.+)")
FUNCTION = re.compile(r"pub (?:const |unsafe )*fn ([\w:]+)")
TERM = r"ryo_relations::terms::types::(?:DeclarationKind|DependencyKind|DependencyOrigin|MappingKind|ParameterKind|ValueKind)"


def conversion_types(items, rel):
    """Index the two halves of each opaque wrapper conversion, including its borrow lifetime."""
    opaque = {m[1] for _, line in items if (m := re.fullmatch(rf"pub struct ({PATH}(?:<'\w+>)?)", line))}
    headers = {m.groups() for _, line in items if (m := FROM.fullmatch(line))}
    # The owned file bytes move their original allocation. The digest keeps the fork's 128 bits.
    named_payloads = {
        ("ryo_language::author::types::Bytes", "Vec<u8>"),
        ("ryo_language::author::types::DependencyFingerprint", "u128"),
    }
    if rel == "benchmarks/api.txt":
        named_payloads.update({("ExitCode", "i32"), ("RequestedBytes", "u128")})
    pairs = {(wrapper, raw) for wrapper, raw in headers if wrapper in opaque and (raw, wrapper) in headers
            and (re.fullmatch(RAW, raw) or (wrapper, raw) in named_payloads)}
    return pairs


def cache_input_impls(items):
    """Cache accepts bytes or text at construction and keeps extraction inside the adapter."""
    declarations = {line for _, line in items}
    constructors = set()
    for wrapper in ("ryo_cache::BuildIdentity", "ryo_cache::CacheFailure"):
        if f"pub struct {wrapper}" in declarations:
            constructors.update(line for line in declarations if (header := FROM.fullmatch(line))
                                and header.groups() == ("String", wrapper) and not line.startswith("impl<"))
    lifetime = r"'(?!static\b|_\b)\w+"
    if any(re.fullmatch(rf"pub struct ryo_cache::KeyField<{lifetime}>", line) for line in declarations):
        constructors.update(line for line in declarations if re.fullmatch(
            rf"impl<({lifetime})> (?:core::convert::|std::convert::)?From<&\1 \[u8\]> for ryo_cache::KeyField<\1>", line))
    return constructors


def borrowed_counter_impls(items):
    """U12 permits reading either opaque heap counter through a borrowed conversion."""
    allowed = set()
    bodies = {line for _, line in items}
    for wrapper, scalar in (("AllocationCount", "u64"), ("RequestedBytes", "u128")):
        if "pub struct " + wrapper not in bodies:
            continue
        constructors, readers = set(), set()
        for line in bodies:
            header = FROM.fullmatch(line)
            if not header:
                continue
            source, target = header.groups()
            if (source, target) == (scalar, wrapper):
                constructors.add(line)
            lifetime = re.match(r"impl<('\w+)> ", line)
            if target == scalar and source == ("&" + lifetime[1] + " " if lifetime else "&") + wrapper:
                readers.add(line)
        if constructors and readers:
            allowed.update(constructors | readers)
    return allowed


def string_view_impls(items, conversions):
    """W5: check the declared payload or conversion pair before accepting a text view."""
    owned = {wrapper for wrapper, raw in conversions if raw == "String"}
    boxed = re.compile(rf"pub struct ({PATH})\(pub Box<str>\)")
    owned.update(m[1] for _, line in items if (m := boxed.fullmatch(line)))
    borrowed = set()
    for wrapper, raw in conversions:
        m = re.fullmatch(rf"({PATH})<('\w+)>", wrapper)
        if m and raw == f"&{m[2]} str":
            borrowed.add(m[1])

    convert = r"(?:core::convert::|std::convert::)?AsRef<str>"
    owned_view = re.compile(rf"impl {convert} for ({PATH})")
    borrowed_view = re.compile(rf"impl(?:<('(?!static\b|_\b)\w+)>)? {convert} for ({PATH})<(?(1)\1|'_)>")
    return {line for _, line in items
            if ((m := owned_view.fullmatch(line)) and m[1] in owned)
            or ((m := borrowed_view.fullmatch(line)) and m[2] in borrowed)}


def byte_view_impls(items):
    """M2.105: match both impls by wrapper path after verifying each lifetime locally."""
    lifetime = r"'(?!static\b|_\b)\w+"
    convert = r"(?:core::convert::|std::convert::)?"
    opaque = re.compile(rf"pub struct ({PATH})<{lifetime}>")
    source = re.compile(rf"impl<({lifetime})> {convert}From<&\1 \[u8\]> for ({PATH})<\1>")
    view = re.compile(rf"impl(?:<({lifetime})>)? {convert}AsRef<\[u8\]> for ({PATH})<(?(1)\1|'_)>")
    wrappers = {m[1] for _, line in items if (m := opaque.fullmatch(line))}
    sources = {line: m[2] for _, line in items if (m := source.fullmatch(line))}
    views = {line: m[2] for _, line in items if (m := view.fullmatch(line))}
    paired = wrappers.intersection(sources.values(), views.values())
    return {line for line, wrapper in (sources | views).items() if wrapper in paired}


def split_arguments(text):
    """Split a listing's parameters or fields outside nested Rust delimiters."""
    depth = start = 0
    for i, ch in enumerate(text):
        if ch in "([{<": depth += 1
        elif ch in ")]}>" and text[i-1:i] != "-": depth -= 1
        elif ch == "," and not depth:
            yield text[start:i].strip()
            start = i + 1
    if text[start:].strip(): yield text[start:].strip()


def numeric_width(raw):
    if raw.endswith("size"): return rf"(?:core::mem::)?size_of::<{raw}>\(\)"
    return str(int(raw[1:]) // 8)


def module_constructor(owner, name, generics, params, result, conversions, exports):
    """Check a service constructor against its sibling wrapper's reversible conversion."""
    if not owner.endswith("::service") or not result.startswith("-> "):
        return False
    returned = re.fullmatch(rf"({PATH})(<'\w+>)?", result[3:])
    if not returned:
        return False
    declared = exports.get(returned[1], returned[1])
    concept = owner.removesuffix("::service")
    for wrapper, raw in conversions:
        record, _, lifetime = wrapper.partition("<")
        if record != declared or record.rpartition("::")[0] != concept + "::types":
            continue
        if name.endswith("_from_le_bytes") and not generics and re.fullmatch(INTEGER, raw):
            if not lifetime and not returned[2] and re.fullmatch(rf"\[u8;\s*{numeric_width(raw)}\]", params):
                return True
        if name.endswith("_literal") and lifetime and raw == "&" + lifetime[:-1] + " str":
            explicit = re.fullmatch(r"<('(?!static\b|_\b)\w+), const N: usize>", generics)
            if explicit and returned[2] == f"<{explicit[1]}>":
                return bool(re.fullmatch(rf"&{explicit[1]} \[u8;\s*N\]", params))
        if name.endswith("_literal") and generics == "<const N: usize>":
            if raw == "&'static str" and not lifetime and not returned[2]:
                return bool(re.fullmatch(r"&'static \[u8;\s*N\]", params))
            if lifetime and raw == "&" + lifetime[:-1] + " str" and returned[2] == "<'_>":
                return bool(re.fullmatch(r"&\[u8;\s*N\]", params))
    return False


def checked_text(body, conversions, exports):
    """Remove only the type positions sanctioned by the ledger before scanning the remaining types."""
    impl = FROM.fullmatch(body)
    if impl:
        source, target = impl.groups()
        if (source, target) in conversions or (target, source) in conversions: return ""
        if target == "&'static str" and re.fullmatch(rf"(?:&'\w+ )?{TERM}", source): return ""
    fn = FUNCTION.match(body)
    if fn:
        # A generic bound can itself contain parentheses, e.g. FnMut(T).
        i = fn.end()
        if body[i:i+1] == "<":
            depth = 1
            i += 1
            while i < len(body) and depth:
                if body[i] == "<": depth += 1
                if body[i] == ">" and body[i-1] != "-": depth -= 1
                i += 1
        if body[i:i+1] != "(": return body
        end = skip_parens(body, i)
        generics, params, result = body[fn.end():i], body[i+1:end-1], body[end:].strip()
        owner, _, method = fn[1].rpartition("::")
        if body.startswith("pub const fn ") and module_constructor(
                owner, method, generics, params, result, conversions, exports):
            return ""
        identity = "ryo_language::connection::concepts::vocabulary::types::ParseConfigurationIdentity"
        if (fn[1] == identity + "::literal" and body.startswith("pub const fn ")
                and generics == "<const N: usize>"
                and result in ("-> Self", "-> " + identity + "<'static>")
                and re.fullmatch(r"&'static \[u8;\s*N\]", params)
                and (identity + "<'a>", "&'a str") in conversions):
            return ""
        if body.startswith("pub const fn ") and result == "-> Self":
            for wrapper, raw in conversions:
                if wrapper.split("<")[0] != owner: continue
                if method == "from_le_bytes" and not generics and re.fullmatch(INTEGER, raw):
                    if re.fullmatch(rf"\[u8;\s*{numeric_width(raw)}\]", params): return ""
                lifetime = re.fullmatch(r"&('\w+) str", raw)
                if method == "literal" and lifetime and generics == "<const N: usize>":
                    if re.fullmatch(rf"&{lifetime[1]} \[u8;\s*N\]", params): return ""
        if fn[1] == "ryo_symbols::intern::interface::Intern::intern_all":
            result = re.sub(r"(\bwhere B: )AsRef<\[u8\]>(?=$|,)", r"\1AsRef", result)
        types = [re.sub(r"^(?:mut )?\w+\s*:(?!:)\s*", "", p) for p in split_arguments(params)]
        return " ".join([generics, *types, result])

    fields = re.fullmatch(r"(pub (?:struct|enum) [^{]+)\{(.*)\}(.*)", body)
    if fields:
        types = [re.sub(r"^(?:pub )?\w+\s*:(?!:)\s*", "", f) for f in split_arguments(fields[2])]
        return " ".join([fields[1], *types, fields[3]])

    return body


def check(path, rel):
    out, items = [], []
    derived = set()
    with open(path, errors="replace") as listing:
        for n, raw in enumerate(listing, 1):
            if raw.startswith("# NO LONGER PUBLIC"): break
            declaration = re.match(rf"^pub struct ({PATH})  \[derives: ([^\]]+)\]", raw)
            if declaration:
                derived.update((declaration[1], trait) for trait in declaration[2].split(", "))
            body = strip(raw)
            if ITEM.match(body) and not re.match(r"^pub mod ", body):
                items.append((n, body))
    exports = {}
    for _, line in items:
        exported = re.fullmatch(rf"pub use ({PATH})(?: as ([A-Z]\w*))?", line)
        if exported:
            path = exported[1]
            exports[path.split("::")[0] + "::" + (exported[2] or path.split("::")[-1])] = path
    conversions = conversion_types(items, rel)
    views = byte_view_impls(items) | string_view_impls(items, conversions)
    if rel == "outbound/cache/api.txt":
        views.update(cache_input_impls(items))
    if rel == "benchmarks/api.txt":
        views.update(borrowed_counter_impls(items))
    for n, body in items:
        marker = re.fullmatch(rf"impl (zerocopy::(?:Immutable|IntoBytes)) for ({PATH}) where ({INTEGER}): \1", body)
        if marker and (marker[2], marker[1]) in derived and (marker[2], marker[3]) in conversions:
            continue
        if body in views: continue
        plain = checked_text(body, conversions, exports)
        plain = re.sub(r"(?<![\w:])(?:::)?(?:alloc|std|core)::(?:string|boxed|vec|primitive)::", "", plain)
        hits = [m.group(1) for m in PRIM.finditer(plain)]
        tuple_input = body
        if rel == "domain/programs/api.txt" and body.startswith("pub struct ryo_programs::load::types::AdmittedRule {"):
            # The coverage field pairs the plan's slice with its rule coverage. Check every other tuple normally.
            tuple_input = re.sub(r"([,{]\s*pub coverage:\s*)Vec<\(ryo_plan::BindingSlice,\s*ryo_programs::RuleCoverage\)>(?=\s*[,}])",
                                 r"\1Vec<_>", body)
        hits += tuples(tuple_input)
        hits += ["Option"] * bool(OPTION.search(body))
        if hits: out.append(f"{rel}:{n}: {', '.join(dict.fromkeys(hits))}: {body[:160]}")
    return out

lines = []
for dirpath, _, files in sorted(os.walk(ROOT)):
    if "api.txt" not in files or "/inputs" in dirpath: continue
    p = os.path.join(dirpath, "api.txt")
    if open(p, errors="replace").readline().startswith("DROPPED"): continue  # owner 29 Nov: "crate? delete both."
    lines += check(p, os.path.relpath(p, ROOT))
for l in lines: print(l)
print(f"check-plain: {len(lines)} lines with a bare primitive or an Option", file=sys.stderr)
sys.exit(1 if lines else 0)
