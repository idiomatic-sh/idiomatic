load("markdown/vale/directives.star", "suppress")

QUERY = query(
    select.ast("text-span", capture = r"((?i)\b(?:\w+nised?|colour|labour|centre)\b)"),
    suppress = suppress(["Google.Spelling"]),
)
