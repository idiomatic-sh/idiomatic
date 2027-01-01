load("markdown/vale/directives.star", "suppress")

QUERY = query(
    select.ast("text-span", capture = r"((?:from|between)\s\d+\s?-\s?\d+)"),
    suppress = suppress(["Google.Ranges"]),
)
