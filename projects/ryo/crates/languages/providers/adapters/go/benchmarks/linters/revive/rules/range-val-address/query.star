load("go/revive/revive-directives.star", "suppress")

def arm0():
    rc = child("range-clause", tag = "define")
    u = contains("unary-expression", tag = "and")
    decl = declaration("range-clause")
    return select.ast("for-statement").has(rc.first(), field("body", "block").has(u.has(field("operand", "identifier").has(decl)))).has(decl.start.is_(rc.start)).emit(u)

QUERY = query(
    arm0(),
    suppress = suppress(["range-val-address"]),
)
