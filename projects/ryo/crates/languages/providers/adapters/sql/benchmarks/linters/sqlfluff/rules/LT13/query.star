load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

QUERY = query(
    select.contents(matches = r"^[ \t\r\n]+"),
    suppress = suppress(["LT13"]),
)
