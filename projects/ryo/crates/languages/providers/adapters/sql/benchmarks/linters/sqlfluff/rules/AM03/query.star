load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

QUERY = query(
    select.ast("order-by-item").has(parent("order-by-clause").has(child("order-by-item").has(child("keyword", matches = r"(?i)^(asc|desc)$")))).no(child("keyword", matches = r"(?i)^(asc|desc)$")),
    suppress = suppress(["AM03"]),
)
