load("bash/shellcheck/shellcheck-directives.star", "suppress")

QUERY = query(
    select.ast("unary-expression").has(field("operator", "test-operator", static_name = "-n"), child(["string", "raw-string"], string_decoded = not_("")).no(child(["simple-expansion", "expansion", "command-substitution", "arithmetic-expansion"]))),
    suppress = suppress(["SC2157"]),
)
