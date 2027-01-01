load("markdown/vale/directives.star", "suppress")

QUERY = query(
    select.ast("text-span", capture = r"((?i)\b(?:we'(?:ve|re)|we|ours?|us|let's)\b)"),
    suppress = suppress(["Google.We"]),
)
