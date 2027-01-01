load("markdown/vale/directives.star", "suppress")

QUERY = query(
    select.ast("text-span", capture = r"((?i)\bwill\b)"),
    suppress = suppress(["Google.Will"]),
)
