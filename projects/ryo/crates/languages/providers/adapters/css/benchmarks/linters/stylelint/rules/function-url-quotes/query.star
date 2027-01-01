load("css/stylelint/stylelint-directives.star", "suppress")

QUERY = query(
    select.ast("url-token"),
    suppress = suppress(["function-url-quotes"]),
)
