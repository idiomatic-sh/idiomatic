load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    al = field("names", "alias")
    m = field("name", "identifier")
    a = field("asname", "identifier")
    return select.ast("import").has(al.has(m, a)).has(m.text.ends_with(concat(".", a.text))).emit(al)

QUERY = query(
    arm0(),
    suppress = suppress(["PLR0402"]),
)
