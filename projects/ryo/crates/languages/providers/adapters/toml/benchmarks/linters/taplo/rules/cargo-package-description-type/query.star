def arm0():
    p = select.glob("**", path_matches = r"(?:^|/)Cargo\.toml$").ast("pair")
    v = field("value", ["integer", "float", "boolean", "datetime", "array"])
    return p.has(v).has(p.qualified_name.is_("package.description")).emit(v)

QUERY = query(arm0())
