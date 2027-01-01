load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

QUERY = query(
    select.ast("derived-table").has(parent("join")),
    suppress = suppress(["ST05"]),
)
