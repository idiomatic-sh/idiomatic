load("haskell/hlint/hlint-directives.star", "suppress")

def arm0():
    l = field("left-operand")
    r = field("right-operand")
    t = field("then")
    e = field("else")
    return select.ast("conditional").has(field("if", "infix", op = [">=", ">"]).has(l, r), t, e).has(l.expression_key.is_(t.expression_key), r.expression_key.is_(e.expression_key))

def arm1():
    l = field("left-operand")
    r = field("right-operand")
    t = field("then")
    e = field("else")
    return select.ast("conditional").has(field("if", "infix", op = ["<=", "<"]).has(l, r), t, e).has(l.expression_key.is_(e.expression_key), r.expression_key.is_(t.expression_key))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["Use max"]),
)
