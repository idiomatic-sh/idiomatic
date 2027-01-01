load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    h = select.ast("except-handler")
    a = field("name", "identifier")
    e = field("exc", "name")
    return h.has(a, field("body", "raise").has(e).no(field("cause"))).has(a.static_name.is_(e.static_name)).emit(e).keyed(h)

def arm1():
    h = select.ast("except-handler")
    a = field("name", "identifier")
    e = field("exc", "name")
    return h.has(a, field("body", not_("try")).has(contains("raise", outside = "try").has(e).no(field("cause")))).has(a.static_name.is_(e.static_name)).emit(e).keyed(h)

def arm2():
    h = select.ast("except-handler")
    a = field("name", "identifier")
    e = field("exc", "name")
    return h.has(a, field("body", "try").has(field("handlers", "except-handler").has(contains("raise", outside = "try").has(e).no(field("cause"))).no(field("name")))).has(a.static_name.is_(e.static_name)).emit(e).keyed(h)

def arm3():
    h = select.ast("except-handler")
    a = field("name", "identifier")
    e = field("exc", "name")
    return h.has(a, field("body", "try").has(field("body", not_("raise")).has(contains("raise", outside = "try").has(e).no(field("cause"))))).has(a.static_name.is_(e.static_name)).emit(e).keyed(h)

def arm4():
    h = select.ast("except-handler")
    a = field("name", "identifier")
    e = field("exc", "name")
    return h.has(a, field("body", "try").has(field("body", "try").has(field("handlers", "except-handler").has(contains("raise", outside = "try").has(e).no(field("cause")))))).has(a.static_name.is_(e.static_name)).emit(e).keyed(h)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
    ],
    suppress = suppress(["TRY201"]),
)
