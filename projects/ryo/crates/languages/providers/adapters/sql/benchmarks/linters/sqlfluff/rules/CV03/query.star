load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0():
    item = child("select-item")
    c = child("comma")
    return select.ast("select").has(item.last(), c).has(c.start.is_(ge(item.end))).emit(c)

QUERY = query(
    arm0(),
    suppress = suppress(["CV03"]),
)
