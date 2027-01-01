load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0():
    c = select.ast("cte")
    return c.has(c.binding_reads.is_(0))

QUERY = query(
    arm0(),
    suppress = suppress(["ST03"]),
)
