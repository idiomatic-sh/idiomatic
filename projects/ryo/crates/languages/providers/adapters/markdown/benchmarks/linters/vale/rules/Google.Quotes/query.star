load("markdown/vale/directives.star", "suppress")

QUERY = query(
    select.ast("text-span", capture = r"(\x22[^\x22]+\x22[.,?])"),
    suppress = suppress(["Google.Quotes"]),
)
