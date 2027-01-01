load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0():
    prev_item = after()
    k = child("keyword")
    return select.ast(["where-clause", "group-by-clause", "having-clause", "order-by-clause"]).has(prev_item.last(), k.first()).no(ancestor("window-spec")).has(k.line.is_(prev_item.end_line)).emit(k)

QUERY = query(
    arm0(),
    suppress = suppress(["LT14"]),
)
