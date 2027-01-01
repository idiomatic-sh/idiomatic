load("markdown/markdownlint/directives.star", "suppress")

QUERY = query(
    [
        select.ast("blank-line").has(prev("blockquote"), next("blockquote")),
        select.ast("blank-line").has(prev("blockquote"), next("blank-line").has(next("blockquote"))),
        select.ast("blank-line").has(prev("blank-line").has(prev("blockquote")), next("blockquote")),
    ],
    suppress = suppress(["MD028", "no-blanks-blockquote"]),
)
