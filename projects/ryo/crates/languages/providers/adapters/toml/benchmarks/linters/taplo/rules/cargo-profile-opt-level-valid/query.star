def arm0():
    p = select.glob("**", path_matches = r"(?:^|/)Cargo\.toml$").ast("pair")
    s = field("value", "string")
    return p.has(s).has(p.qualified_name.matches(r"^profile\.[^.]+\.opt-level$"), s.string_decoded.matches(not_(r"^(?:0|1|2|3|s|z)$"))).emit(s)

def arm1(branch):
    p = select.glob("**", path_matches = r"(?:^|/)Cargo\.toml$").ast("pair")
    n = field("value", "integer")
    base = p.has(n).has(p.qualified_name.matches(r"^profile\.[^.]+\.opt-level$"))
    if branch == 0:
        return base.has(n.numeric_value.is_(lt(0))).emit(n)
    else:
        return base.has(n.numeric_value.is_(gt(3))).emit(n)

QUERY = query([arm0()] + [arm1(branch) for branch in range(2)])
