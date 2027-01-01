def arm0():
    t = select.glob("**", path_matches = r"(?:^|/)Cargo\.toml$").ast("array-table")
    k = field("key", "key")
    return t.has(k).no(child("pair", static_name = "name")).has(t.static_name.matches(r"^(?:bin|example|test|bench)$")).emit(k)

QUERY = query(arm0())
