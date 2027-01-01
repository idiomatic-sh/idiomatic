load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    n = field("name", "identifier")
    return select.glob("**", path_matches = r"\.pyi$").ast(["function-def", "async-function-def"]).has(n).count(field("body"), gt(1)).emit(n)

QUERY = query(
    arm0(),
    suppress = suppress(["PYI048"]),
)
