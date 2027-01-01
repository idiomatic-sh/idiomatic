load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

QUERY = query(
    select.ast("semi-colon").has(prev("semi-colon")),
    suppress = suppress(["ST12"]),
)
