def arm0():
    p = select.glob("**", path_matches = r"(?:^|/)Cargo\.toml$").ast("pair")
    a = field("value", "array")
    return p.has(a.count(child("string"), gt(5))).has(p.qualified_name.is_("package.categories")).emit(a)

QUERY = query(arm0())
