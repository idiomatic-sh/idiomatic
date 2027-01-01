load("markdown/markdownlint/directives.star", "suppress")

QUERY = query(
    select.line(matches = r"\t"),
    suppress = suppress(["MD010", "no-hard-tabs"]),
)
