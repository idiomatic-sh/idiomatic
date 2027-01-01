load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    c = field("targets", ["tuple", "list"])
    return select.ast("assign").has(c.has(field("elts", "starred").count(after(), gt(255))).count(field("elts", "starred"), 1)).emit(c)

def arm1():
    c = field("targets", ["tuple", "list"])
    return select.ast("assign").has(c.has(field("elts", "starred").count(before(), gt(16777215))).count(field("elts", "starred"), 1)).emit(c)

def arm2():
    c = field("target", ["tuple", "list"])
    return select.ast(["for", "async-for", "comprehension"]).has(c.has(field("elts", "starred").count(after(), gt(255))).count(field("elts", "starred"), 1)).emit(c)

def arm3():
    c = field("target", ["tuple", "list"])
    return select.ast(["for", "async-for", "comprehension"]).has(c.has(field("elts", "starred").count(before(), gt(16777215))).count(field("elts", "starred"), 1)).emit(c)

def arm4():
    c = field("optional-vars", ["tuple", "list"])
    return select.ast("withitem").has(c.has(field("elts", "starred").count(after(), gt(255))).count(field("elts", "starred"), 1)).emit(c)

def arm5():
    c = field("optional-vars", ["tuple", "list"])
    return select.ast("withitem").has(c.has(field("elts", "starred").count(before(), gt(16777215))).count(field("elts", "starred"), 1)).emit(c)

def arm6():
    c = contains(["tuple", "list"], outside = ["attribute", "subscript", "call"])
    return select.ast("assign").has(field("targets", ["tuple", "list", "starred"]).has(c.has(field("elts", "starred").count(after(), gt(255))).count(field("elts", "starred"), 1))).emit(c)

def arm7():
    c = contains(["tuple", "list"], outside = ["attribute", "subscript", "call"])
    return select.ast("assign").has(field("targets", ["tuple", "list", "starred"]).has(c.has(field("elts", "starred").count(before(), gt(16777215))).count(field("elts", "starred"), 1))).emit(c)

def arm8():
    c = contains(["tuple", "list"], outside = ["attribute", "subscript", "call"])
    return select.ast(["for", "async-for", "comprehension"]).has(field("target", ["tuple", "list", "starred"]).has(c.has(field("elts", "starred").count(after(), gt(255))).count(field("elts", "starred"), 1))).emit(c)

def arm9():
    c = contains(["tuple", "list"], outside = ["attribute", "subscript", "call"])
    return select.ast(["for", "async-for", "comprehension"]).has(field("target", ["tuple", "list", "starred"]).has(c.has(field("elts", "starred").count(before(), gt(16777215))).count(field("elts", "starred"), 1))).emit(c)

def arm10():
    c = contains(["tuple", "list"], outside = ["attribute", "subscript", "call"])
    return select.ast("withitem").has(field("optional-vars", ["tuple", "list", "starred"]).has(c.has(field("elts", "starred").count(after(), gt(255))).count(field("elts", "starred"), 1))).emit(c)

def arm11():
    c = contains(["tuple", "list"], outside = ["attribute", "subscript", "call"])
    return select.ast("withitem").has(field("optional-vars", ["tuple", "list", "starred"]).has(c.has(field("elts", "starred").count(before(), gt(16777215))).count(field("elts", "starred"), 1))).emit(c)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
        arm6(),
        arm7(),
        arm8(),
        arm9(),
        arm10(),
        arm11(),
    ],
    suppress = suppress(["F621"]),
)
