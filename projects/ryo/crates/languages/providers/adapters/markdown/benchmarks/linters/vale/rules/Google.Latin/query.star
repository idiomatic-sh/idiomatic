load("markdown/vale/directives.star", "suppress")

QUERY = query(
    select.ast("text-span", capture = r"((?i)\b(?:eg|e\.g\.|ie|i\.e\.))(?:[\s,;]|$)"),
    suppress = suppress(["Google.Latin"]),
)
