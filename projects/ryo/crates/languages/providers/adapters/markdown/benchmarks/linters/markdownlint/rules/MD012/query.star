load("markdown/markdownlint/directives.star", "suppress")

QUERY = query(
    select.ast("blank-line").has(prev("blank-line")),
    suppress = suppress(["MD012", "no-multiple-blanks"]),
)
