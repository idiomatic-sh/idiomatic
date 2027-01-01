def arm0():
    p = select.glob("**", path_matches = r"(?:^|/)Cargo\.toml$").ast("pair")
    s = field("value", "string", string_decoded = "*")
    return p.has(s).has(p.qualified_name.matches(r"^(?:(?:dev-|build-)?dependencies\.[^.]+|(?:dev-|build-)?dependencies\.[^.]+\.version)$")).emit(s)

QUERY = query(arm0())
