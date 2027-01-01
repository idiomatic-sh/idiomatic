load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0():
    a = field("alias", "column-alias")
    p = field("alias", "column-alias")
    return select.ast("select-item").has(a, after("select-item").has(p)).has(a.static_name.is_(p.static_name)).emit(a)

QUERY = query(
    arm0(),
    suppress = suppress(["AL08"]),
)
