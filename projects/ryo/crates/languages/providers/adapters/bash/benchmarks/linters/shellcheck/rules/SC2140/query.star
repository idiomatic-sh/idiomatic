load("bash/shellcheck/shellcheck-directives.star", "suppress")

QUERY = query(
    select.ast("word").has(parent("concatenation"), prev("string"), next("string")),
    suppress = suppress(["SC2140"]),
)
