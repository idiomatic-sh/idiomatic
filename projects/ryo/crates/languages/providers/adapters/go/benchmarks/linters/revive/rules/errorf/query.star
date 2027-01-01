load("go/revive/revive-directives.star", "suppress")

def arm0():
    outer = field("function", "selector-expression")
    inner = field("function", "selector-expression")
    return select.ast("call-expression").has(outer.has(field("field", "field-identifier", text = "New")), field("arguments", "argument-list").has(child("call-expression").has(inner.has(field("field", "field-identifier", text = "Sprintf")))).count(child(), 1)).has(outer.qualified_name.is_(["errors.New", "github.com/pkg/errors.New"]), inner.qualified_name.is_("fmt.Sprintf"))

QUERY = query(
    arm0(),
    suppress = suppress(["errorf"]),
)
