def arm0():
    p = select.glob("**", path_matches = r"(?:^|/)Cargo\.toml$").ast("pair")
    s = field("value", "string")
    return p.has(s).has(p.qualified_name.is_("package.name"), s.string_decoded.matches(not_(r"^[A-Za-z][A-Za-z0-9_-]*$"))).emit(s)

QUERY = query(arm0())
