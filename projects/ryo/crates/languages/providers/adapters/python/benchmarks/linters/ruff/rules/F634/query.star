load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    t = field("test", "tuple")
    return select.ast("if").has(t.has(field("elts"))).emit(t)

QUERY = query(
    [
        arm0(),
        select.ast("tuple").has(field("elts"), parent("elif-else-clause")),
    ],
    suppress = suppress(["F634"]),
)
