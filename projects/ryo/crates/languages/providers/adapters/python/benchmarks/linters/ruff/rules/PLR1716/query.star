load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    c1 = field("values", "compare", tag = ["less", "lessequal"])
    n1 = field("comparators", "name")
    c2 = field("values", "compare", tag = ["less", "lessequal"], start = gt(c1.start))
    n2 = field("left", "name")
    return select.ast("bool-op").has(
        child("name-token", text = "and"),
        c1.has(n1.no(before()).last()).no(child(["greater", "greaterequal", "eqequal", "notequal", "name-token"])),
        c2.has(n2).no(child(["greater", "greaterequal", "eqequal", "notequal", "name-token"])).first(),
    ).no(field("values", not_("compare"))).has(c2.field_index.is_(c1.field_index + 1), n1.static_name.is_(n2.static_name)).emit(c1).span(c1, c2)

def arm1():
    c1 = field("values", "compare", tag = ["greater", "greaterequal"])
    n1 = field("comparators", "name")
    c2 = field("values", "compare", tag = ["greater", "greaterequal"], start = gt(c1.start))
    n2 = field("left", "name")
    return select.ast("bool-op").has(
        child("name-token", text = "and"),
        c1.has(n1.no(before()).last()).no(child(["less", "lessequal", "eqequal", "notequal", "name-token"])),
        c2.has(n2).no(child(["less", "lessequal", "eqequal", "notequal", "name-token"])).first(),
    ).no(field("values", not_("compare"))).has(c2.field_index.is_(c1.field_index + 1), n1.static_name.is_(n2.static_name)).emit(c1).span(c1, c2)

QUERY = query(
    [arm0(), arm1()],
    suppress = suppress(["PLR1716"]),
)
