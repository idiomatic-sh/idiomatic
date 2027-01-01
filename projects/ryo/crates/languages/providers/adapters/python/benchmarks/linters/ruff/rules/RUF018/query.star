load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    ne = contains("named-expr")
    t = field("target", "name")
    return select.ast("assert").has(ne.has(t)).has(t.binding_reads.is_(gt(0))).emit(ne)

def arm1():
    t = field("target", "name")
    r = contains("name")
    return select.ast("named-expr").has(t, ancestor("assert").has(r)).has(t.binding_reads.is_(1), r.binding_id.is_(t.binding_id), r.binding_access.is_("read"))

def arm2():
    ne = contains("named-expr")
    t = field("target", "name")
    r = field("test", "name")
    return select.ast("assert").has(ne.has(t), before("assert").has(r)).has(t.binding_reads.is_(1), r.binding_id.is_(t.binding_id), r.binding_access.is_("read")).emit(ne)

QUERY = query(
    arm0(),
    unless = [
        arm1(),
        arm2(),
    ],
    suppress = suppress(["RUF018"]),
)
