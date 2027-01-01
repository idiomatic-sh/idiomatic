def arm0():
    p = select.glob("**", path_matches = r"(?:^|/)Cargo\.toml$").ast("pair")
    s = field("value", "string")
    return p.has(s).has(p.qualified_name.matches(r"^profile\.[^.]+\.lto$"), s.string_decoded.matches(not_(r"^(?:off|thin|fat)$"))).emit(s)

def arm1():
    p = select.glob("**", path_matches = r"(?:^|/)Cargo\.toml$").ast("pair")
    v = field("value", ["integer", "float", "datetime", "array", "inline-table"])
    return p.has(v).has(p.qualified_name.matches(r"^profile\.[^.]+\.lto$")).emit(v)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
)
