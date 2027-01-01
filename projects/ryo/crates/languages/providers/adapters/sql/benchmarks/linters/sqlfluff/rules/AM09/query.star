load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0():
    l = field("limit", "limit-clause")
    return select.ast("query").has(l).no(field("order-by", "order-by-clause")).emit(l)

QUERY = query(
    arm0(),
    suppress = suppress(["AM09"]),
)
