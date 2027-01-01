load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

QUERY = query(
    select.ast("else-branch").has(field("result", "null-lit")),
    suppress = suppress(["ST01"]),
)
