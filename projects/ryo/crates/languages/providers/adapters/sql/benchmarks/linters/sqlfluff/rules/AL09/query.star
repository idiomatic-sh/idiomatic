load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0():
    c = field("operand", "column-ref")
    a = field("alias", "column-alias")
    return select.ast("select-item").has(c, a).has(c.static_name.is_(a.static_name)).emit(a)

QUERY = query(
    arm0(),
    suppress = suppress(["AL09"]),
)
