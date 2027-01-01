load("markdown/vale/directives.star", "suppress")

QUERY = query(
    select.ast("text-span", capture = r"(\b[^\s-]+ly-\w+\b)"),
    suppress = suppress(["Google.LyHyphens"]),
)
