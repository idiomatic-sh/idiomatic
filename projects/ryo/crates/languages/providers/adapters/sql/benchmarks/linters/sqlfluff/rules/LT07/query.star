load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0():
    q = field("body", "query")
    lp = child("l-paren")
    rp = child("r-paren")
    return select.ast("cte").has(q, lp, rp.last()).has(lp.line.is_(not_(rp.line)), rp.line.is_(q.end_line)).emit(rp)

QUERY = query(
    arm0(),
    suppress = suppress(["LT07"]),
)
