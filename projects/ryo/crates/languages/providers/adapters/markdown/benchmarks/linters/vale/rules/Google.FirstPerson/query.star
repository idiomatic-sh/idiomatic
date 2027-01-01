load("markdown/vale/directives.star", "suppress")

QUERY = query(
    [
        select.ast("text-span", capture = r"(?:^|\s)((?i)I)[\s,]"),
        select.ast("text-span", capture = r"((?i)\b(?:I'm|me|my|mine)\b)"),
    ],
    suppress = suppress(["Google.FirstPerson"]),
)
