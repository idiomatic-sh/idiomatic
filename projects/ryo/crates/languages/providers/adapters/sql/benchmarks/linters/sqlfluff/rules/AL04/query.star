load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0():
    a = select.ast("table-alias")
    return a.has(a.binding_state.is_("alternative-declarations"))

QUERY = query(
    arm0(),
    suppress = suppress(["AL04"]),
)
