load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    n = field("value", "named-expr")
    return select.ast("expr").has(n).emit(n)

QUERY = query(
    arm0(),
    suppress = suppress(["PLW0131"]),
)
