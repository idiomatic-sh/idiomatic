load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0():
    c = select.ast("comma")
    return c.has(leading_gap(c).matches(r"\n"), trailing_gap(c).matches(not_(r"\n")))

QUERY = query(
    arm0(),
    suppress = suppress(["LT04"]),
)
