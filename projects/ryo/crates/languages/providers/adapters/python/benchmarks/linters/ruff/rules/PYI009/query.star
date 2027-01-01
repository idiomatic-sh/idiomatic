load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    p = field("body", "pass")
    return select.glob("**", path_matches = r"\.pyi$").ast(["function-def", "async-function-def", "class-def"]).has(p).count(field("body"), 1).emit(p)

QUERY = query(
    arm0(),
    suppress = suppress(["PYI009"]),
)
