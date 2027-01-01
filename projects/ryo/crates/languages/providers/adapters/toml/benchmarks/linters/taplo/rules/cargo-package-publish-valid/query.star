def arm0():
    p = select.glob("**", path_matches = r"(?:^|/)Cargo\.toml$").ast("pair")
    v = field("value", ["string", "integer", "float", "datetime"])
    return p.has(v).has(p.qualified_name.is_("package.publish")).emit(v)

QUERY = query(arm0())
