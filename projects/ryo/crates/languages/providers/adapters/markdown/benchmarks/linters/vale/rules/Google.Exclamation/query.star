load("markdown/vale/directives.star", "suppress")

QUERY = query(
    select.ast("text-span", capture = r"(\w+!(?:\s|$))"),
    suppress = suppress(["Google.Exclamation"]),
)
