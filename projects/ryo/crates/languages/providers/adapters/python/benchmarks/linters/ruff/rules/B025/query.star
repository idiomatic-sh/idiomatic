load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    h1 = field("handlers", "except-handler")
    e1 = field("type", ["name", "attribute"])
    h2 = field("handlers", "except-handler")
    e2 = field("type", ["name", "attribute"])
    return select.ast(["try", "try-star"]).has(h1.has(e1), h2.has(e2)).has(h1.start.is_(lt(h2.start)), e1.qualified_name.is_(e2.qualified_name)).emit(e2)

def arm1():
    h1 = field("handlers", "except-handler")
    e1 = field("type", ["name", "attribute"])
    h2 = field("handlers", "except-handler")
    e2 = field("type", ["name", "attribute"])
    return select.ast(["try", "try-star"]).has(h1.has(e1), h2.has(e2)).has(h1.start.is_(lt(h2.start)), e1.expression_key.is_(e2.expression_key)).emit(e2)

def arm2():
    h1 = field("handlers", "except-handler")
    e1 = field("elts", ["name", "attribute"])
    h2 = field("handlers", "except-handler")
    e2 = field("type", ["name", "attribute"])
    return select.ast(["try", "try-star"]).has(h1.has(field("type", "tuple").has(e1)), h2.has(e2)).has(h1.start.is_(lt(h2.start)), e1.qualified_name.is_(e2.qualified_name)).emit(e2)

def arm3():
    h1 = field("handlers", "except-handler")
    e1 = field("elts", ["name", "attribute"])
    h2 = field("handlers", "except-handler")
    e2 = field("type", ["name", "attribute"])
    return select.ast(["try", "try-star"]).has(h1.has(field("type", "tuple").has(e1)), h2.has(e2)).has(h1.start.is_(lt(h2.start)), e1.expression_key.is_(e2.expression_key)).emit(e2)

def arm4():
    h1 = field("handlers", "except-handler")
    e1 = field("type", ["name", "attribute"])
    h2 = field("handlers", "except-handler")
    e2 = field("elts", ["name", "attribute"])
    return select.ast(["try", "try-star"]).has(h1.has(e1), h2.has(field("type", "tuple").has(e2))).has(h1.start.is_(lt(h2.start)), e1.qualified_name.is_(e2.qualified_name)).emit(e2)

def arm5():
    h1 = field("handlers", "except-handler")
    e1 = field("type", ["name", "attribute"])
    h2 = field("handlers", "except-handler")
    e2 = field("elts", ["name", "attribute"])
    return select.ast(["try", "try-star"]).has(h1.has(e1), h2.has(field("type", "tuple").has(e2))).has(h1.start.is_(lt(h2.start)), e1.expression_key.is_(e2.expression_key)).emit(e2)

def arm6():
    h1 = field("handlers", "except-handler")
    e1 = field("elts", ["name", "attribute"])
    h2 = field("handlers", "except-handler")
    e2 = field("elts", ["name", "attribute"])
    return select.ast(["try", "try-star"]).has(h1.has(field("type", "tuple").has(e1)), h2.has(field("type", "tuple").has(e2))).has(h1.start.is_(lt(h2.start)), e1.qualified_name.is_(e2.qualified_name)).emit(e2)

def arm7():
    h1 = field("handlers", "except-handler")
    e1 = field("elts", ["name", "attribute"])
    h2 = field("handlers", "except-handler")
    e2 = field("elts", ["name", "attribute"])
    return select.ast(["try", "try-star"]).has(h1.has(field("type", "tuple").has(e1)), h2.has(field("type", "tuple").has(e2))).has(h1.start.is_(lt(h2.start)), e1.expression_key.is_(e2.expression_key)).emit(e2)

def arm8():
    e1 = field("elts", ["name", "attribute"])
    e2 = field("elts", ["name", "attribute"])
    return select.ast("except-handler").has(field("type", "tuple").has(e1, e2)).has(e1.start.is_(lt(e2.start)), e1.qualified_name.is_(e2.qualified_name)).emit(e2)

def arm9():
    e1 = field("elts", ["name", "attribute"])
    e2 = field("elts", ["name", "attribute"])
    return select.ast("except-handler").has(field("type", "tuple").has(e1, e2)).has(e1.start.is_(lt(e2.start)), e1.expression_key.is_(e2.expression_key)).emit(e2)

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
    ],
    unless = [
        arm8(),
        arm9(),
    ],
    suppress = suppress(["B025"]),
)
