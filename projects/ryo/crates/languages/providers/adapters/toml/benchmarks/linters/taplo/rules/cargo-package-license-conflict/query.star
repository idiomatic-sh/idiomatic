def arm0():
    t = select.glob("**", path_matches = r"(?:^|/)Cargo\.toml$").ast("table")
    k = field("key", "key")
    return t.has(child("pair", static_name = "license"), child("pair", static_name = "license-file").has(k)).has(t.qualified_name.is_("package")).emit(k)

QUERY = query(arm0())
