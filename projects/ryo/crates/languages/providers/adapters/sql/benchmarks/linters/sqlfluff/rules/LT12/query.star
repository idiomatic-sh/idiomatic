load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

QUERY = query(
    [
        select.contents(matches = not_(r"\n$"), text = not_("")),
        select.contents(matches = r"\n\n$"),
    ],
    suppress = suppress(["LT12"]),
)
