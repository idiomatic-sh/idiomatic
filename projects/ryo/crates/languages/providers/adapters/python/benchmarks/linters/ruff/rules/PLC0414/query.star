load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    n = field("name", "identifier")
    an = field("asname", "identifier")
    return select.glob("**", path_matches = not_(r"(?:^|/)__init__\.py$|\.pyi$")).ast("alias").has(n, an).has(n.static_name.is_(an.static_name))

QUERY = query(
    arm0(),
    suppress = suppress(["PLC0414"]),
)
