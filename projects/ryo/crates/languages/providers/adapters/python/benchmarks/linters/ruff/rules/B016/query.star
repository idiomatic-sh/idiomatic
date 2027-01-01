load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    c = field("exc", "constant")
    return select.ast("raise").has(c).emit(c)

QUERY = query(
    arm0(),
    suppress = suppress(["B016"]),
)
