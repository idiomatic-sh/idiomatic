load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0():
    op = select.ast("neq")
    return op.has(first_in_file(op.text).is_(not_(op.text)))

QUERY = query(
    arm0(),
    suppress = suppress(["CV01"]),
)
