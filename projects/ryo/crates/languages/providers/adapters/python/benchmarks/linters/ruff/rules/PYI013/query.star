load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    s = field("body", "expr")
    return select.ast("class-def").has(s.has(field("value", "constant", text = "..."))).count(field("body"), gt(1)).emit(s)

QUERY = query(
    arm0(),
    suppress = suppress(["PYI013"]),
)
