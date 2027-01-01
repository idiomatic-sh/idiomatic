load("yaml/yamllint/yamllint-directives.star", "suppress")

QUERY = query(
    select.line(capture = r"([ \t]+)$"),
    suppress = suppress(["trailing-spaces"]),
)
