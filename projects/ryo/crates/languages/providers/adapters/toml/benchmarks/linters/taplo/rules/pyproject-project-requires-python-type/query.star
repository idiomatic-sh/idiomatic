def arm0():
    p = select.glob("**", path_matches = r"(?:^|/)pyproject\.toml$").ast("pair")
    v = field("value", ["integer", "float", "boolean", "datetime", "array", "inline-table"])
    return p.has(v).has(p.qualified_name.is_("project.requires-python")).emit(v)

QUERY = query(arm0())
