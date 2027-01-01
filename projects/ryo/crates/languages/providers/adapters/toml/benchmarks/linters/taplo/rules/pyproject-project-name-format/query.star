def arm0():
    p = select.glob("**", path_matches = r"(?:^|/)pyproject\.toml$").ast("pair")
    s = field("value", "string")
    return p.has(s).has(p.qualified_name.is_("project.name"), s.string_decoded.matches(not_(r"^[A-Za-z0-9](?:[A-Za-z0-9._-]*[A-Za-z0-9])?$"))).emit(s)

QUERY = query(arm0())
