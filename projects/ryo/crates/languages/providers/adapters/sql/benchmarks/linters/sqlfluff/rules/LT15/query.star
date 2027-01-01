load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

QUERY = query(
    [
        select.line(outside = "string-lit", text = "").has(prev(text = "").has(prev(text = ""))),
        select.line(outside = "string-lit", text = "").has(prev(text = "").has(prev(matches = not_(r";[ \t]*(?:--.*)?$"), text = not_("")))),
    ],
    suppress = suppress(["LT15"]),
)
