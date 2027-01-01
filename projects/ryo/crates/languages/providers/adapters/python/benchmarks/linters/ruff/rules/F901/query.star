load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    n = field("exc", "name")
    return select.ast("raise").has(n).has(n.static_name.is_("NotImplemented")).emit(n)

def arm1():
    n = field("func", "name")
    return select.ast("raise").has(field("exc", "call").has(n)).has(n.static_name.is_("NotImplemented")).emit(n)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["F901"]),
)
