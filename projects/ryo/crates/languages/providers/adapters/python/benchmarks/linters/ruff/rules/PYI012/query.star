load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    p = field("body", "pass")
    return select.glob("**", path_matches = r"\.pyi$").ast("class-def").has(p).count(field("body"), gt(1)).emit(p)

QUERY = query(
    arm0(),
    suppress = suppress(["PYI012"]),
)
