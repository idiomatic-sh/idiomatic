load("python/ruff/noqa-directives.star", "suppress")

IGNORE_RE = not_(r"^(_+|(_+[a-zA-Z0-9_]*[a-zA-Z0-9]+?))$")
NAME_OUT = ["attribute", "subscript", "call"]

def arm0():
    n2 = field("targets", "name")
    return select.ast("assign").count(child("equal", text = "="), gt(1)).has(
        n2,
        field("targets", "name", static_name = n2.static_name, start = lt(n2.start)).first(),
    ).has(n2.static_name.matches(IGNORE_RE)).emit(n2)

def arm1():
    n2 = contains("name", outside = NAME_OUT)
    return select.ast("assign").has(
        field("targets", ["tuple", "list", "starred"]).has(n2),
        field("targets", "name", static_name = n2.static_name, start = lt(n2.start)).first(),
    ).has(n2.static_name.matches(IGNORE_RE)).emit(n2)

def arm2():
    n2 = field("targets", "name")
    return select.ast("assign").has(
        n2,
        field("targets", ["tuple", "list", "starred"]).has(contains("name", outside = NAME_OUT, static_name = n2.static_name, start = lt(n2.start)).first()).first(),
    ).has(n2.static_name.matches(IGNORE_RE)).emit(n2)

def arm3():
    n2 = contains("name", outside = NAME_OUT)
    return select.ast("assign").has(
        field("targets", ["tuple", "list", "starred"]).has(n2),
        field("targets", ["tuple", "list", "starred"]).has(contains("name", outside = NAME_OUT, static_name = n2.static_name, start = lt(n2.start)).first()).first(),
    ).has(n2.static_name.matches(IGNORE_RE)).emit(n2)

QUERY = query(
    [arm0(), arm1(), arm2(), arm3()],
    suppress = suppress(["PLW0128"]),
)
