load("markdown/vale/directives.star", "suppress")

QUERY = query(
    select.ast("text-span", capture = r"(\d+(?:st|nd|rd|th)\b)"),
    suppress = suppress(["Google.Ordinal"]),
)
