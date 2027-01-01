load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

QUERY = query(
    [
        select.ast("binary-expr", op = ["=", "!=", "<>"]).has(field("right", "null-lit")),
        select.ast("binary-expr", op = ["=", "!=", "<>"]).has(field("left", "null-lit")),
    ],
    suppress = suppress(["CV05"]),
)
