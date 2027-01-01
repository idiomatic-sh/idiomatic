load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0():
    l = field("left")
    r = field("right")
    op = child(["eq", "neq", "lt", "gt", "lt-eq", "gt-eq", "plus", "minus", "mul", "div", "mod", "string-concat"])
    return select.ast("binary-expr").has(l, r, op).has(op.start.is_(ge(l.end)), op.end.is_(le(r.start)), op.line.is_(l.end_line), op.end_line.is_(lt(r.line))).emit(op)

def arm1():
    l = field("left")
    r = field("right")
    op = child("keyword", matches = r"(?i)^(and|or)$")
    return select.ast("binary-expr").has(l, r, op).has(op.start.is_(ge(l.end)), op.end.is_(le(r.start)), op.line.is_(l.end_line), op.end_line.is_(lt(r.line))).emit(op)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["LT03"]),
)
