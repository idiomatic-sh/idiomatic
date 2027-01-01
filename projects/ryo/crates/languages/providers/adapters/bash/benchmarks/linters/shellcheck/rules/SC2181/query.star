load("bash/shellcheck/shellcheck-directives.star", "suppress")

QUERY = query(
    select.ast("test-command").has(contains("simple-expansion").has(child("special-variable-name", static_name = "?"))),
    suppress = suppress(["SC2181"]),
)
