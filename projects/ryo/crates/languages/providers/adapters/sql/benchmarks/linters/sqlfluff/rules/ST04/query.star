load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

QUERY = query(
    select.ast("case-expr").has(parent("else-branch")),
    suppress = suppress(["ST04"]),
)
