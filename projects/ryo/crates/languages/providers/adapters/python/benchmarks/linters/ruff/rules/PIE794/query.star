load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    s1 = field("body", "assign")
    n1 = field("targets", "name")
    s2 = field("body", "assign")
    n2 = field("targets", "name")
    return select.ast("class-def").has(s1.has(n1).count(field("targets"), 1), s2.has(n2).count(field("targets"), 1)).has(n1.static_name.is_(n2.static_name), s2.start.is_(gt(s1.start))).emit(s2)

def arm1():
    s1 = field("body", "assign")
    n1 = field("targets", "name")
    s2 = field("body", "ann-assign")
    n2 = field("target", "name")
    return select.ast("class-def").has(s1.has(n1).count(field("targets"), 1), s2.has(n2)).has(n1.static_name.is_(n2.static_name), s2.start.is_(gt(s1.start))).emit(s2)

def arm2():
    s1 = field("body", "ann-assign")
    n1 = field("target", "name")
    s2 = field("body", "assign")
    n2 = field("targets", "name")
    return select.ast("class-def").has(s1.has(n1), s2.has(n2).count(field("targets"), 1)).has(n1.static_name.is_(n2.static_name), s2.start.is_(gt(s1.start))).emit(s2)

def arm3():
    s1 = field("body", "ann-assign")
    n1 = field("target", "name")
    s2 = field("body", "ann-assign")
    n2 = field("target", "name")
    return select.ast("class-def").has(s1.has(n1), s2.has(n2)).has(n1.static_name.is_(n2.static_name), s2.start.is_(gt(s1.start))).emit(s2)

def arm4():
    s = field("body", "assign")
    n = field("targets", "name")
    r = field("value", "name")
    return select.ast("class-def").has(s.has(n, r.first()).count(field("targets"), 1)).has(n.static_name.is_(r.static_name)).emit(s)

def arm5():
    s = field("body", "assign")
    n = field("targets", "name")
    r = contains("name")
    return select.ast("class-def").has(s.has(n, field("value").has(r).first()).count(field("targets"), 1)).has(n.static_name.is_(r.static_name)).emit(s)

def arm6():
    s = field("body", "ann-assign")
    n = field("target", "name")
    r = field("value", "name")
    return select.ast("class-def").has(s.has(n, r.first())).has(n.static_name.is_(r.static_name)).emit(s)

def arm7():
    s = field("body", "ann-assign")
    n = field("target", "name")
    r = contains("name")
    return select.ast("class-def").has(s.has(n, field("value").has(r).first())).has(n.static_name.is_(r.static_name)).emit(s)

def arm8():
    s1 = field("body", "assign")
    n1 = field("targets", "name")
    r = contains("name")
    s2 = field("body", "assign")
    n2 = field("targets", "name")
    return select.ast("class-def").has(s1.has(n1, field("value").has(r).first()).count(field("targets"), 1), s2.has(n2).count(field("targets"), 1)).count(field("body", "assign"), 2).has(n1.static_name.is_(r.static_name), n1.static_name.is_(n2.static_name), s2.start.is_(gt(s1.start))).emit(s2)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
    unless = [
        arm4(),
        arm5(),
        arm6(),
        arm7(),
        arm8(),
    ],
    suppress = suppress(["PIE794"]),
)
