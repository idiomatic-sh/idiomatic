load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

QUERY = query(
    select.ast("column-alias").no(child("keyword", matches = r"(?i)^as$")),
    suppress = suppress(["AL02"]),
)
