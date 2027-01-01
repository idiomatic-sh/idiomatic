def arm0():
    p = select.glob("**", path_matches = r"(?:^|/)pyproject\.toml$").ast("pair")
    v = field("value", ["string", "integer", "float", "boolean", "datetime", "inline-table"])
    return p.has(v).has(p.qualified_name.is_("build-system.requires")).emit(v)

QUERY = query(
    [
        arm0(),
        select.glob("**", path_matches = r"(?:^|/)pyproject\.toml$").ast(["integer", "float", "boolean", "datetime", "array", "inline-table"]).has(parent("array", qualified_name = "build-system.requires")),
    ],
)
