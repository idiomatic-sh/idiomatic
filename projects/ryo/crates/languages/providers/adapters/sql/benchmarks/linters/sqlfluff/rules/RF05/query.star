load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0():
    id = select.ast(["column-ref", "table-ref", "table-alias", "column-alias", "cte"])
    return id.has(id.static_name.matches(r"[^A-Za-z0-9_]"))

QUERY = query(
    arm0(),
    suppress = suppress(["RF05"]),
)
