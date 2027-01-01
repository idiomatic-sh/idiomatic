def arm0():
    t = select.glob("**", path_matches = r"(?:^|/)pyproject\.toml$").ast("table")
    k = field("key", "key")
    return t.has(k).no(child("pair", static_name = "requires")).has(t.qualified_name.is_("build-system")).emit(k)

QUERY = query(arm0())
