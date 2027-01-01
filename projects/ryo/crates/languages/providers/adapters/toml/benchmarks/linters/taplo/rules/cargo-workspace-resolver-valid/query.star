def arm0():
    p = select.glob("**", path_matches = r"(?:^|/)Cargo\.toml$").ast("pair")
    v = field("value", "string")
    return p.has(v).has(p.qualified_name.is_("workspace.resolver"), v.string_decoded.matches(not_(r"^[123]$"))).emit(v)

def arm1():
    p = select.glob("**", path_matches = r"(?:^|/)Cargo\.toml$").ast("pair")
    v = field("value", ["integer", "float", "boolean", "datetime", "array", "inline-table"])
    return p.has(v).has(p.qualified_name.is_("workspace.resolver")).emit(v)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
)
