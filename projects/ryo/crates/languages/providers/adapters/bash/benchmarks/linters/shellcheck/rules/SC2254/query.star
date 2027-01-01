load("bash/shellcheck/shellcheck-directives.star", "suppress")

QUERY = query(
    select.ast(["simple-expansion", "expansion"]).has(parent("case-item")),
    suppress = suppress(["SC2254"]),
)
