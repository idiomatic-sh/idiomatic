load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    c = field("msg", "constant")
    return select.ast("assert").has(c.no(child("string-part"))).emit(c)

QUERY = query(
    arm0(),
    suppress = suppress(["RUF040"]),
)
