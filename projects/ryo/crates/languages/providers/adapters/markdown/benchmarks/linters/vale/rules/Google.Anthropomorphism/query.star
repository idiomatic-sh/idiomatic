load("markdown/vale/directives.star", "suppress")

QUERY = query(
    select.ast("text-span", capture = r"((?i)\b(?:sees|tells)\b)"),
    suppress = suppress(["Google.Anthropomorphism"]),
)
