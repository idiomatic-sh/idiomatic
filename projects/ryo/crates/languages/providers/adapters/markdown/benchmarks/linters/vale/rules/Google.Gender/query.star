load("markdown/vale/directives.star", "suppress")

QUERY = query(
    [
        select.ast("text-span", capture = r"((?i)\b(?:he/she|s/he)\b)"),
        select.ast("text-span", capture = r"((?i)\(s\)he\b)"),
    ],
    suppress = suppress(["Google.Gender"]),
)
