load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

QUERY = query(
    select.ast("set-operation").has(child("keyword", matches = r"(?i)^union$")).no(child("keyword", matches = r"(?i)^(all|distinct)$")),
    suppress = suppress(["AM02"]),
)
