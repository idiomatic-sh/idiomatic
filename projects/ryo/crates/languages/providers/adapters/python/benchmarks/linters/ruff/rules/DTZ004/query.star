load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    f = field("func", ["name", "attribute"])
    return select.ast("call").has(f).has(f.qualified_name.is_("datetime.datetime.utcfromtimestamp"))

def arm1():
    f = field("func", ["name", "attribute"])
    a0 = parent("attribute")
    return select.ast("call").has(f, a0).has(f.qualified_name.is_("datetime.datetime.utcfromtimestamp"), a0.static_name.is_("astimezone"))

def arm2():
    f = field("func", ["name", "attribute"])
    r1 = parent("attribute")
    a1 = parent("attribute")
    return select.ast("call").has(f, r1.has(parent("call").has(a1))).has(f.qualified_name.is_("datetime.datetime.utcfromtimestamp"), r1.static_name.is_("replace"), a1.static_name.is_("astimezone"))

def arm3():
    f = field("func", ["name", "attribute"])
    r1 = parent("attribute")
    r2 = parent("attribute")
    a2 = parent("attribute")
    return select.ast("call").has(f, r1.has(parent("call").has(r2.has(parent("call").has(a2))))).has(f.qualified_name.is_("datetime.datetime.utcfromtimestamp"), r1.static_name.is_("replace"), r2.static_name.is_("replace"), a2.static_name.is_("astimezone"))

QUERY = query(
    arm0(),
    unless = [
        arm1(),
        arm2(),
        arm3(),
    ],
    suppress = suppress(["DTZ004"]),
)
