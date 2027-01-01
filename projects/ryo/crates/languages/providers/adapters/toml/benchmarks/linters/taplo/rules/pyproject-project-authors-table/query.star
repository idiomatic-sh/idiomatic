def arm0():
    a = parent("array")
    return select.glob("**", path_matches = r"(?:^|/)pyproject\.toml$").ast(["string", "integer", "float", "boolean", "datetime", "array"]).has(a).has(a.qualified_name.matches(r"^project\.(?:authors|maintainers)$"))

QUERY = query(arm0())
