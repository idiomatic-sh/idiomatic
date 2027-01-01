load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

QUERY = query(
    select.ast("join-using"),
    suppress = suppress(["ST07"]),
)
