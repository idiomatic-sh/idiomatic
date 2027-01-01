load("bash/shellcheck/shellcheck-directives.star", "suppress")

QUERY = query(
    select.ast("unary-expression").has(field("operator", "test-operator", static_name = ["-n", "-z"]), child("string").has(child("command-substitution").has(child("command", static_name = ["grep", "egrep", "fgrep"])))),
    suppress = suppress(["SC2143"]),
)
