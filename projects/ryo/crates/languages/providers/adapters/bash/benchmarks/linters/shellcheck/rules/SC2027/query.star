load("bash/shellcheck/shellcheck-directives.star", "suppress")

QUERY = query(
    select.ast(["simple-expansion", "expansion"]).has(parent("concatenation"), prev("string"), next("string")),
    suppress = suppress(["SC2027"]),
)
