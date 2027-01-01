def arm0():
    t = select.glob("**", path_matches = r"(?:^|/)pyproject\.toml$").ast("table")
    k = field("key", "key")
    return t.has(k).no(child("pair", static_name = "version"), child("pair", static_name = "dynamic").has(field("value", "array").has(child("string", string_decoded = "version")))).has(t.qualified_name.is_("project")).emit(k)

QUERY = query(arm0())
