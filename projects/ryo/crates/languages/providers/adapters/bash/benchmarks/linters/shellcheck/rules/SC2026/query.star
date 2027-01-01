load("bash/shellcheck/shellcheck-directives.star", "suppress")

QUERY = query(
    select.ast("word").has(parent("concatenation"), prev("raw-string"), next("raw-string")),
    suppress = suppress(["SC2026"]),
)
