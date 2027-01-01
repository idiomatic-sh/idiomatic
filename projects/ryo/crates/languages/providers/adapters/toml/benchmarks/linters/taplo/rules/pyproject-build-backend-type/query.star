def arm0():
    p = select.glob("**", path_matches = r"(?:^|/)pyproject\.toml$").ast("pair")
    v = field("value", ["integer", "float", "boolean", "datetime", "array", "inline-table"])
    return p.has(v).has(p.qualified_name.is_("build-system.build-backend")).emit(v)

def arm1():
    p = select.glob("**", path_matches = r"(?:^|/)pyproject\.toml$").ast("pair")
    s = field("value", "string", string_decoded = "")
    return p.has(s).has(p.qualified_name.is_("build-system.build-backend")).emit(s)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
)
