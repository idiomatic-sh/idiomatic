load("go/revive/revive-directives.star", "suppress")

def arm0():
    lhs = child()
    fn = field("function", "selector-expression")
    arg = field("operand")
    return select.ast("assignment-statement", tag = "assign").has(field("left", "expression-list").has(lhs.first()).count(child(), 1), field("right", "expression-list").has(child("call-expression").has(fn.has(field("field", "field-identifier", text = ["AddInt32", "AddInt64", "AddUint32", "AddUint64", "AddUintptr"])), field("arguments", "argument-list").has(child("unary-expression", tag = "and").has(arg).first())).first()).count(child(), 1)).has(fn.qualified_name.is_(["sync/atomic.AddInt32", "sync/atomic.AddInt64", "sync/atomic.AddUint32", "sync/atomic.AddUint64", "sync/atomic.AddUintptr"]), lhs.expression_key.is_(arg.expression_key))

QUERY = query(
    arm0(),
    suppress = suppress(["atomic"]),
)
