load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    t = field("target", "name")
    return select.ast(["for", "async-for"]).has(t).has(t.binding_kind.is_("import"), t.binding_access.is_("write")).emit(t)

def arm1():
    t = contains("name")
    return select.ast(["for", "async-for"]).has(field("target", not_("name")).has(t)).has(t.binding_kind.is_("import"), t.binding_access.is_("write")).emit(t)

def arm2():
    b_lo = field("body")
    b_hi = field("body")
    t = contains("name")
    return select.ast("if").has(b_lo.first(), b_hi.last(), field("orelse").has(t)).has(t.binding_kind.is_("import"), t.binding_access.is_("write"), t.binding_id.is_(ge(b_lo.start)), t.binding_id.is_(lt(b_hi.end))).emit(t)

def arm3():
    t = contains("name")
    o_lo = field("orelse")
    o_hi = field("orelse")
    return select.ast("if").has(field("body").has(t), o_lo.first(), o_hi.last()).has(t.binding_kind.is_("import"), t.binding_access.is_("write"), t.binding_id.is_(ge(o_lo.start)), t.binding_id.is_(lt(o_hi.end))).emit(t)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    unless = [
        arm2(),
        arm3(),
    ],
    suppress = suppress(["F402"]),
)
