load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    t = field("type", "tuple")
    return select.ast("except-handler").has(t.no(field("elts", "starred")).count(field("elts"), 1)).emit(t)

QUERY = query(
    arm0(),
    suppress = suppress(["B013"]),
)
