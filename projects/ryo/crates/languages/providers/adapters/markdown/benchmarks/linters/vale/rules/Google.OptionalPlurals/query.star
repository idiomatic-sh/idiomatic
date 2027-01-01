load("markdown/vale/directives.star", "suppress")

QUERY = query(
    select.ast("text-span", capture = r"(\b\w+\(s\))"),
    suppress = suppress(["Google.OptionalPlurals"]),
)
