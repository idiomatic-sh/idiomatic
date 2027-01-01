def arm0():
    t = select.glob("**", path_matches = r"(?:^|/)Cargo\.toml$").ast("table")
    k = field("key", "key")
    return t.has(k).no(child("pair", static_name = "name")).has(t.qualified_name.is_("package")).emit(k)

QUERY = query(arm0())
