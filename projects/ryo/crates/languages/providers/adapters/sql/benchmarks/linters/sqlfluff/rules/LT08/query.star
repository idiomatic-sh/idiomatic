load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0():
    w = field("with", "with-clause")
    b = field("body", ["select", "set-operation", "values"])
    return select.ast("query").has(w, b).has((b.line - w.end_line).is_(lt(2))).emit(b)

def arm1():
    c2 = select.ast("cte")
    c1 = after("cte")
    return c2.has(c1.last()).has((c2.line - c1.end_line).is_(lt(2)))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["LT08"]),
)
