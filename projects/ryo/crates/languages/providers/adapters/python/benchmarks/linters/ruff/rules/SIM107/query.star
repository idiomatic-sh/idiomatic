load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    r = field("finalbody", "return")
    return select.ast("try").has(field("body", "return"), r.first()).emit(r)

def arm1():
    r = field("finalbody", "return")
    return select.ast("try").has(field("handlers", "except-handler").has(field("body", "return")), r.first()).emit(r)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["SIM107"]),
)
