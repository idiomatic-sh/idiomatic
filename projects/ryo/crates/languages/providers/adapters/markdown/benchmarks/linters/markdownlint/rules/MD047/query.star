load("markdown/markdownlint/directives.star", "suppress")

QUERY = query(
    select.contents(matches = not_(r"\n$"), text = not_(""), capture = r"([^\n]+)$"),
    suppress = suppress(["MD047", "single-trailing-newline"]),
)
