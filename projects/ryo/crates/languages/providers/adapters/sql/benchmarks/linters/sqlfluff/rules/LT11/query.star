load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0(branch):
    l = field("left")
    r = field("right")
    op = child("keyword", matches = r"(?i)^(union|intersect|except)$")
    base = select.ast("set-operation").has(l, r, op)
    if branch == 0:
        return base.has(op.line.is_(l.end_line)).emit(op)
    else:
        return base.has(op.end_line.is_(r.line)).emit(op)

QUERY = query(
    [arm0(branch) for branch in range(2)],
    suppress = suppress(["LT11"]),
)
