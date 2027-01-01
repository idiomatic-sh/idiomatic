load("bash/shellcheck/shellcheck-directives.star", "suppress")

QUERY = query(
    select.ast("string").has(parent("command", static_name = "printf"), child(["simple-expansion", "expansion", "command-substitution"])).no(after(["word", "string", "raw-string", "simple-expansion", "expansion", "concatenation"])),
    suppress = suppress(["SC2059"]),
)
