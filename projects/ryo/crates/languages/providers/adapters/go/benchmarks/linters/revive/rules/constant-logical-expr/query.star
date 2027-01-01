load("go/revive/revive-directives.star", "suppress")

def arm0():
    l = field("left")
    r = field("right")
    return select.ast("binary-expression", tag = ["eql", "neq", "lss", "gtr", "leq", "geq", "land", "lor"]).has(l, r).has(l.expression_key.is_(r.expression_key))

QUERY = query(
    arm0(),
    suppress = suppress(["constant-logical-expr"]),
)
