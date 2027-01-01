load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    b = field("body")
    o = field("orelse")
    return select.ast("if-exp").has(b.first(), o.first()).has(b.expression_key.is_(o.expression_key))

QUERY = query(
    arm0(),
    suppress = suppress(["RUF034"]),
)
