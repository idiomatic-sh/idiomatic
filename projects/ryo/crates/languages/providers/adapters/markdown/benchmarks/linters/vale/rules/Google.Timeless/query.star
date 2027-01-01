load("markdown/vale/directives.star", "suppress")

QUERY = query(
    select.ast("text-span", capture = r"((?i)\b(?:currently|latest|soon)\b)"),
    suppress = suppress(["Google.Timeless"]),
)
