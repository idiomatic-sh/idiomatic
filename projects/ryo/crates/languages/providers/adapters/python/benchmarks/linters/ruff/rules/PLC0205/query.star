load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    s = field("body", "assign")
    n = field("targets", "name")
    return select.ast("class-def").has(s.has(n, field("value", "constant").has(child("string-part")))).has(n.static_name.is_("__slots__")).emit(s)

def arm1():
    s = field("body", "assign")
    n = field("targets", "name")
    return select.ast("class-def").has(s.has(n, field("value", "joined-str"))).has(n.static_name.is_("__slots__")).emit(s)

def arm2():
    s = field("body", "ann-assign")
    n = field("target", "name")
    return select.ast("class-def").has(s.has(n, field("value", "constant").has(child("string-part")))).has(n.static_name.is_("__slots__")).emit(s)

def arm3():
    s = field("body", "ann-assign")
    n = field("target", "name")
    return select.ast("class-def").has(s.has(n, field("value", "joined-str"))).has(n.static_name.is_("__slots__")).emit(s)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
    suppress = suppress(["PLC0205"]),
)
