load("go/revive/revive-directives.star", "suppress")

def arm0():
    fn = field("function", "selector-expression")
    return select.ast("call-expression").has(fn.has(field("field", "field-identifier", text = "Errorf")), field("arguments", "argument-list").count(child(), 1)).has(fn.qualified_name.is_("fmt.Errorf"))

QUERY = query(
    arm0(),
    suppress = suppress(["use-errors-new"]),
)
