load("markdown/vale/directives.star", "suppress")

QUERY = query(
    select.ast("text-span", capture = r"([a-z][.?!] {2,}[A-Z]|[a-z][.?!][A-Z])"),
    suppress = suppress(["Google.Spacing"]),
)
