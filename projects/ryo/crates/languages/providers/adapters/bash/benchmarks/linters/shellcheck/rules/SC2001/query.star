load("bash/shellcheck/shellcheck-directives.star", "suppress")

QUERY = query(
    select.ast("command-substitution").has(child("pipeline").has(child("command", static_name = "echo").has(field("argument", "string").has(child("simple-expansion").first(), child("simple-expansion").last())).first(), child("command", static_name = "sed").last())),
    suppress = suppress(["SC2001"]),
)
