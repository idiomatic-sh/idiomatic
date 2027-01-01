load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    t = field("type", "tuple")
    a = field("elts", ["name", "attribute"])
    b = field("elts", ["name", "attribute"])
    return select.ast("except-handler").has(t.has(a, b)).has(a.start.is_(lt(b.start)), a.qualified_name.is_(b.qualified_name)).emit(t)

def arm1():
    t = field("type", "tuple")
    a = field("elts", ["name", "attribute"])
    b = field("elts", ["name", "attribute"])
    return select.ast("except-handler").has(t.has(a, b)).has(a.start.is_(lt(b.start)), a.expression_key.is_(b.expression_key)).emit(t)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["B014"]),
)
