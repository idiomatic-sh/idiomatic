load("markdown/vale/directives.star", "suppress")

QUERY = query(
    select.ast("text-span", capture = r"((?i)\b(?:break-glass|camel ?case|out-of-the-box|swim ?lane)\b)"),
    suppress = suppress(["Google.Jargon"]),
)
