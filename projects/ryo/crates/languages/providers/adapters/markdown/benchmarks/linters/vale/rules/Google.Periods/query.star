load("markdown/vale/directives.star", "suppress")

QUERY = query(
    select.ast("text-span", capture = r"(\b(?:[A-Z]\.){3,})"),
    suppress = suppress(["Google.Periods"]),
)
