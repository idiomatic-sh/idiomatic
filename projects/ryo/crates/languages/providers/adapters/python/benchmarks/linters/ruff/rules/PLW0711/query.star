load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    b = field("type", "bool-op")
    return select.ast("except-handler").has(b).emit(b)

QUERY = query(
    arm0(),
    suppress = suppress(["PLW0711"]),
)
