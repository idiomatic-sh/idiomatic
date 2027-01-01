load("python/ruff/noqa-directives.star", "suppress")

NO_CLS = ancestor("class-def", outside = ["function-def", "async-function-def", "lambda"])

def arm0():
    t = field("targets", "name")
    v = field("value", "name")
    return select.ast("assign").has(t, v.first()).no(NO_CLS).has(t.static_name.is_(v.static_name)).emit(t)

def arm1():
    t = field("target", "name")
    v = field("value", "name")
    return select.ast("ann-assign").has(t, v.first()).no(NO_CLS).has(t.static_name.is_(v.static_name)).emit(t)

def arm2():
    t = field("elts", "name")
    v = field("elts", "name")
    return select.ast("assign").has(field("targets", "tuple").has(t), field("value", "tuple").has(v).first()).no(NO_CLS).has(t.field_index.is_(v.field_index), t.static_name.is_(v.static_name)).emit(t)

def arm3():
    t1 = field("targets", "name")
    t2 = field("targets", "name", static_name = t1.static_name, start = gt(t1.start))
    return select.ast("assign").count(child("equal", text = "="), gt(1)).has(t1, t2.first()).no(NO_CLS).emit(t1)

def arm4():
    t1 = field("elts", "name")
    tup1 = field("targets", "tuple")
    t2 = field("elts", "name", static_name = t1.static_name)
    return select.ast("assign").has(
        tup1.has(t1),
        field("targets", "tuple", start = gt(tup1.start)).has(t2.has(t2.field_index.is_(t1.field_index)).first()).first(),
    ).no(NO_CLS).emit(t1)

def arm5():
    t1 = field("targets", "name")
    return select.ast("assign").has(
        t1,
        field("targets", "name", static_name = t1.static_name, start = lt(t1.start)).first(),
        field("targets", "name", static_name = t1.static_name, start = gt(t1.start)).first(),
    ).emit(t1)

QUERY = query(
    [arm0(), arm1(), arm2(), arm3(), arm4()],
    unless = arm5(),
    suppress = suppress(["PLW0127"]),
)
