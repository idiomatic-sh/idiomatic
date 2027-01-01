load("yaml/yamllint/yamllint-directives.star", "suppress")

QUERY = query(
    select.contents(capture = r"([^\n])$"),
    suppress = suppress(["new-line-at-end-of-file"]),
)
