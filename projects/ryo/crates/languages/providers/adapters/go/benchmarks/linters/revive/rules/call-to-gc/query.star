load("go/revive/revive-directives.star", "suppress")

def arm0():
    fn = field("function", "selector-expression")
    return select.ast("call-expression").has(fn.has(field("field", "field-identifier", text = "GC"))).has(fn.qualified_name.is_("runtime.GC"))

QUERY = query(
    arm0(),
    suppress = suppress(["call-to-gc"]),
)
