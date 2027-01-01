load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    a = field("func", "attribute")
    return select.ast("compare").has(child("name-token", text = "in"), field("comparators", "call").has(a.has(field("value", not_("name")).first()), child("call-arguments", text = "()"))).count(field("comparators"), 1).has(a.static_name.is_("keys"))

def arm1():
    a = field("func", "attribute")
    r = field("value", "name")
    return select.ast("compare").has(child("name-token", text = "in"), field("comparators", "call").has(a.has(r.first()), child("call-arguments", text = "()"))).count(field("comparators"), 1).has(a.static_name.is_("keys"), r.static_name.is_(not_("self")))

def arm2():
    tgt = field("target")
    c = field("iter", "call")
    a = field("func", "attribute")
    return select.ast("comprehension").has(tgt, c.has(a.has(field("value", not_("name")).first()), child("call-arguments", text = "()"))).has(a.static_name.is_("keys")).emit(tgt).span(tgt, c)

def arm3():
    tgt = field("target")
    c = field("iter", "call")
    a = field("func", "attribute")
    r = field("value", "name")
    return select.ast("comprehension").has(tgt, c.has(a.has(r.first()), child("call-arguments", text = "()"))).has(a.static_name.is_("keys"), r.static_name.is_(not_("self"))).emit(tgt).span(tgt, c)

def arm4():
    tgt = field("target")
    c = field("iter", "call")
    a = field("func", "attribute")
    col = child("colon")
    b0 = field("body")
    return select.ast("for").has(tgt, c.has(a.has(field("value", not_("name")).first()), child("call-arguments", text = "()")), col, b0.first()).has(b0.field_index.is_(0), a.static_name.is_("keys"), col.start.is_(ge(c.end)), col.end.is_(le(b0.start)), between(c, col).matches(not_(r"\)"))).emit(tgt).span(tgt, c)

def arm5():
    tgt = field("target")
    c = field("iter", "call")
    a = field("func", "attribute")
    r = field("value", "name")
    col = child("colon")
    b0 = field("body")
    return select.ast("for").has(tgt, c.has(a.has(r.first()), child("call-arguments", text = "()")), col, b0.first()).has(b0.field_index.is_(0), a.static_name.is_("keys"), r.static_name.is_(not_("self")), col.start.is_(ge(c.end)), col.end.is_(le(b0.start)), between(c, col).matches(not_(r"\)"))).emit(tgt).span(tgt, c)

def arm6():
    tgt = field("target")
    c = field("iter", "call")
    a = field("func", "attribute")
    rp = child("rpar")
    col = child("colon")
    b0 = field("body")
    return select.ast("for").has(tgt, c.has(a.has(field("value", not_("name")).first()), child("call-arguments", text = "()")), rp, col.first(), b0.first()).has(b0.field_index.is_(0), a.static_name.is_("keys"), rp.start.is_(ge(c.end)), rp.end.is_(le(col.start)), col.end.is_(le(b0.start)), between(rp, col).matches(not_(r"\)"))).emit(tgt).span(tgt, rp)

def arm7():
    tgt = field("target")
    c = field("iter", "call")
    a = field("func", "attribute")
    r = field("value", "name")
    rp = child("rpar")
    col = child("colon")
    b0 = field("body")
    return select.ast("for").has(tgt, c.has(a.has(r.first()), child("call-arguments", text = "()")), rp, col.first(), b0.first()).has(b0.field_index.is_(0), a.static_name.is_("keys"), r.static_name.is_(not_("self")), rp.start.is_(ge(c.end)), rp.end.is_(le(col.start)), col.end.is_(le(b0.start)), between(rp, col).matches(not_(r"\)"))).emit(tgt).span(tgt, rp)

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
    suppress = suppress(["SIM118"]),
)
