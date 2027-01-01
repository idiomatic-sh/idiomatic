load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    l = field("left", "binary-expression", op = ["==", "===", "<", ">"])
    a = field("left", not_("call-expression"))
    b = field("right", not_("call-expression"))
    r = field("right", "binary-expression", op = ["==", "===", "<", ">"])
    c = field("left")
    d = field("right")
    return select.ast("logical-expression", op = "||").has(l.has(a, b), r.has(c, d)).no(child("punctuator", text = "(")).has(a.expression_key.is_(c.expression_key), b.expression_key.is_(d.expression_key), l.op.is_(not_(r.op)))

def arm1():
    l = field("left", "binary-expression", op = ["==", "==="])
    a = field("left", not_("call-expression"))
    b = field("right", not_("call-expression"))
    r = field("right", "binary-expression", op = ["<", ">"])
    c = field("left")
    d = field("right")
    return select.ast("logical-expression", op = "||").has(l.has(a, b), r.has(c, d)).no(child("punctuator", text = "(")).has(a.expression_key.is_(d.expression_key), b.expression_key.is_(c.expression_key), l.op.is_(not_(r.op)))

def arm2():
    l = field("left", "binary-expression", op = ["<=", ">="])
    a = field("left", not_("call-expression"))
    b = field("right", not_("call-expression"))
    r = field("right", "binary-expression", op = ["<=", ">="])
    c = field("left")
    d = field("right")
    return select.ast("logical-expression", op = "&&").has(l.has(a, b), r.has(c, d)).no(child("punctuator", text = "(")).has(a.expression_key.is_(c.expression_key), b.expression_key.is_(d.expression_key), l.op.is_(not_(r.op)))

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["double-comparisons"]),
)
