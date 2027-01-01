load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

QUERY = query(
    select.ast("join").has(child("keyword", matches = r"(?i)^join$")).no(child("keyword", matches = r"(?i)^(inner|left|right|full|cross|natural|semi|anti|asof|straight_join)$")),
    suppress = suppress(["AM05"]),
)
