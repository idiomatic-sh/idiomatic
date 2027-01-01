load("go/revive/revive-directives.star", "suppress")

def arm0():
    n = field("name", "identifier")
    c = contains("call-expression", outside = ["if-statement", "expression-switch-statement", "type-switch-statement", "select-statement", "for-statement", "func-literal"])
    callee = field("function", "identifier")
    return select.ast("function-declaration").has(n.first(), field("body", "block").has(child("statement-list").has(c.has(callee)).no(child(["if-statement", "expression-switch-statement", "type-switch-statement", "select-statement", "for-statement"])))).has(n.text.is_(callee.text)).emit(c)

def arm1():
    r = field("name", "identifier")
    n = field("name", "field-identifier")
    c = contains("call-expression", outside = ["if-statement", "expression-switch-statement", "type-switch-statement", "select-statement", "for-statement", "func-literal"])
    recv = field("operand", "identifier")
    meth = field("field", "field-identifier")
    return select.ast("method-declaration").has(field("receiver", "parameter-list").has(child("parameter-declaration").has(r.first()).first()), n.first(), field("body", "block").has(child("statement-list").has(c.has(field("function", "selector-expression").has(recv, meth))).no(child(["if-statement", "expression-switch-statement", "type-switch-statement", "select-statement", "for-statement"])))).has(n.text.is_(meth.text), r.text.is_(recv.text)).emit(c)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["unconditional-recursion"]),
)
