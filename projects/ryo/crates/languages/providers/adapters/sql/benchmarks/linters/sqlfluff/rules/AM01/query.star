load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

QUERY = query(
    select.ast("select").has(child("keyword", matches = r"(?i)^distinct$"), field("group-by", "group-by-clause")),
    suppress = suppress(["AM01"]),
)
