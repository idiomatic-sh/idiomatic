load("yaml/yamllint/yamllint-directives.star", "suppress")

QUERY = query(
    select.contents(capture = r"^[^\r\n]*(\r\n)"),
    suppress = suppress(["new-lines"]),
)
