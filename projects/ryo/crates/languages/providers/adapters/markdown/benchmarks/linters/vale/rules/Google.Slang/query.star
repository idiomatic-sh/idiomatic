load("markdown/vale/directives.star", "suppress")

QUERY = query(
    select.ast("text-span", capture = r"((?i)\b(?:tl;dr|ymmv|rtfm|imo|fwiw)\b)"),
    suppress = suppress(["Google.Slang"]),
)
