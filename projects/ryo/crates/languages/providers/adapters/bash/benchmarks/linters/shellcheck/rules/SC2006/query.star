load("bash/shellcheck/shellcheck-directives.star", "suppress")

QUERY = query(
    select.ast("command-substitution").has(child("backtick")),
    suppress = suppress(["SC2006"]),
)
