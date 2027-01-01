load("yaml/yamllint/yamllint-directives.star", "suppress")

QUERY = query(
    [
        select.contents(capture = r"^(?:\r?\n)*(\r?\n)[^\r\n]"),
        select.contents(capture = r"^(?:\r?\n)+(\r?\n)$"),
        select.contents(capture = r"[^\r\n]\r?\n(?:\r?\n)*(\r?\n)$"),
        select.contents(capture = r"(?m)^[^\r\n]+\r?\n(?:\r?\n){2,}(\r?\n)"),
    ],
    suppress = suppress(["empty-lines"]),
)
