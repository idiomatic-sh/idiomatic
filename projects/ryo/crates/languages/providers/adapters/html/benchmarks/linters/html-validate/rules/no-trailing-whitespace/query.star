load("html/html-validate/html-validate-directives.star", "suppress")

QUERY = query(
    select.line(matches = r"[ \t]+$"),
    suppress = suppress(["no-trailing-whitespace"]),
)
