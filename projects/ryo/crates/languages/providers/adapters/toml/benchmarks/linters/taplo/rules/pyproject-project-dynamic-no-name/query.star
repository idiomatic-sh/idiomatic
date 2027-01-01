def arm0():
    s = select.glob("**", path_matches = r"(?:^|/)pyproject\.toml$").ast("string")
    return s.has(parent("array", qualified_name = "project.dynamic")).has(s.string_decoded.is_("name"))

QUERY = query(arm0())
