def arm0():
    p = select.glob("**", path_matches = r"(?:^|/)Cargo\.toml$").ast("pair")
    s = field("value", "string")
    return p.has(s).has(p.qualified_name.is_("package.edition"), s.string_decoded.matches(not_(r"^(?:2015|2018|2021|2024)$"))).emit(s)

QUERY = query(arm0())
