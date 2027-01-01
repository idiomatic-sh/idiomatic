def arm0():
    p = select.glob("**", path_matches = r"(?:^|/)Cargo\.toml$").ast("pair")
    s = field("value", "string")
    return p.has(s).has(p.qualified_name.matches(r"^profile\.[^.]+\.panic$"), s.string_decoded.matches(not_(r"^(?:unwind|abort)$"))).emit(s)

QUERY = query(arm0())
