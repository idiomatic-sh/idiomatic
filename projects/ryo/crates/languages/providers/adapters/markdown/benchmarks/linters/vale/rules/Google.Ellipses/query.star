load("markdown/vale/directives.star", "suppress")

QUERY = query(
    select.ast("text-span", capture = r"(\.\.\.)"),
    suppress = suppress(["Google.Ellipses"]),
)
