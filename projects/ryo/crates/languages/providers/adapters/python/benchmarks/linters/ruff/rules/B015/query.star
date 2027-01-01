load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    c = field("value", "compare")
    return select.ast("expr").has(c).emit(c)

QUERY = query(
    arm0(),
    suppress = suppress(["B015"]),
)
