#!/usr/bin/env python3
"""check-plain.py [CONTRACTS_DIR]: prints one line per bare primitive (str, String, the integers, the floats, bool, char,
a tuple, &[u8]) and every `Option<..>` in any public signature or field of any api.txt: owner, 28 Nov, "no public
contracts have plain types" and "optional is moronic" (the Option check added 28 Nov, bead ryo-fmx3.1.13.23.4.114).
Skipped: the `# NO LONGER PUBLIC` section (to the end of the file), comment lines, the tag after two spaces and `[`, and a
newtype definition `pub struct X(pub T)` (one field), which is where a primitive is given its name. The unit type `()` is
not a tuple. Prints nothing and exits 0 when every listing is clean."""
import os, re, sys
ROOT = sys.argv[1] if len(sys.argv) > 1 else os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PRIM = re.compile(r"(?<![A-Za-z0-9_:])(str|String|bool|char|u8|u16|u32|u64|u128|usize|i8|i16|i32|i64|i128|isize|f32|f64)(?![A-Za-z0-9_]|::)")
NEWTYPE = re.compile(r"^pub struct [A-Za-z0-9_:]+(<[^()]*>)?\(pub [^,()]+(\([^()]*\))?[^,()]*\)(\s+where .*)?$")
ITEM = re.compile(r"^(pub(\([a-z ]+\))? |impl)")
OPTION = re.compile(r"(?<![A-Za-z0-9_])(?:(?:core|std)::option::)?Option\s*<")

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

def check(path, rel):
    out = []
    for n, raw in enumerate(open(path, errors="replace"), 1):
        if raw.startswith("# NO LONGER PUBLIC"): break
        if raw.lstrip().startswith("#") or not raw.strip(): continue
        body = strip(raw)
        if not ITEM.match(body) and not re.match(r"^pub ", body): continue
        if re.match(r"^pub (use|mod) ", body): continue
        if NEWTYPE.match(body):
            if OPTION.search(body): out.append(f"{rel}:{n}: Option: {body[:160]}")
            continue
        if re.match(r"^impl\b.*\bfor\b", body) and re.search(r"core::fmt::(Display|Debug)|Clone|Copy|Default|Drop|Eq\b|Hash\b|Ord\b|Send\b|Sync\b", body.split(" for ")[0]):
            continue
        plain = re.sub(r"\b(?:alloc|std|core)::(?:string|boxed|vec|primitive)::", "", body)
        hits = [m.group(1) for m in PRIM.finditer(plain)]
        hits += tuples(body)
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
