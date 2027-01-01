load("bash/shellcheck/shellcheck-directives.star", "suppress")

QUERY = query(
    select.ast("function-definition").has(field("name", "word", binding_reads = 0), ancestor("program").has(child("command"))),
    suppress = suppress(["SC2329"]),
)
