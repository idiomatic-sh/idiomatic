load("css/stylelint/stylelint-directives.star", "suppress")

QUERY = query(
    select.ast("bad-string-token").no(after("bad-string-token")),
    suppress = suppress(["string-no-newline"]),
)
