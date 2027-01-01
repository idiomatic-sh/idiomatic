load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    c = field("targets", ["tuple", "list"])
    return select.ast("assign").has(c.count(field("elts", "starred"), gt(1))).emit(c)

def arm1():
    c = field("target", ["tuple", "list"])
    return select.ast(["for", "async-for", "comprehension"]).has(c.count(field("elts", "starred"), gt(1))).emit(c)

def arm2():
    c = field("optional-vars", ["tuple", "list"])
    return select.ast("withitem").has(c.count(field("elts", "starred"), gt(1))).emit(c)

def arm3():
    c = contains(["tuple", "list"], outside = ["attribute", "subscript", "call"])
    return select.ast("assign").has(field("targets", ["tuple", "list", "starred"]).has(c.count(field("elts", "starred"), gt(1)))).emit(c)

def arm4():
    c = contains(["tuple", "list"], outside = ["attribute", "subscript", "call"])
    return select.ast(["for", "async-for", "comprehension"]).has(field("target", ["tuple", "list", "starred"]).has(c.count(field("elts", "starred"), gt(1)))).emit(c)

def arm5():
    c = contains(["tuple", "list"], outside = ["attribute", "subscript", "call"])
    return select.ast("withitem").has(field("optional-vars", ["tuple", "list", "starred"]).has(c.count(field("elts", "starred"), gt(1)))).emit(c)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
    ],
    suppress = suppress(["F622"]),
)
