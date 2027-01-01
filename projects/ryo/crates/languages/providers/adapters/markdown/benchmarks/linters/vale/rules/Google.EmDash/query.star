load("markdown/vale/directives.star", "suppress")

QUERY = query(
    select.ast("text-span", capture = r"(\s[—–]\s)"),
    suppress = suppress(["Google.EmDash"]),
)
