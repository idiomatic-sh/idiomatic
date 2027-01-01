load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

QUERY = query(
    select.ast("join").has(child("keyword", matches = r"(?i)^right$")),
    suppress = suppress(["CV08"]),
)
