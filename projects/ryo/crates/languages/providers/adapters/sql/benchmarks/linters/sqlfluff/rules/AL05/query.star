load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0():
    a = select.ast("table-alias")
    return a.has(a.binding_reads.is_(0))

QUERY = query(
    arm0(),
    suppress = suppress(["AL05"]),
)
