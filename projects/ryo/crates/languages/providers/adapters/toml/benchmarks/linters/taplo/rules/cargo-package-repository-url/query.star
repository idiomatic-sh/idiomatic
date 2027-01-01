def arm0():
    p = select.glob("**", path_matches = r"(?:^|/)Cargo\.toml$").ast("pair")
    s = field("value", "string")
    return p.has(s).has(p.qualified_name.is_("package.repository"), s.string_decoded.matches(not_(r"^(?:https?|ssh|git)://"))).emit(s)

QUERY = query(arm0())
