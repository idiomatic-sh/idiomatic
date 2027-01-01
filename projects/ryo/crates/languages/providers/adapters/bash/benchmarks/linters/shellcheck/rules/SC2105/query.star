load("bash/shellcheck/shellcheck-directives.star", "suppress")

QUERY = query(
    select.ast("command").has(field("name", "command-name").has(child("word", static_name = ["break", "continue"]))).no(ancestor(["for-statement", "while-statement", "c-style-for-statement"]), ancestor("function-definition")),
    suppress = suppress(["SC2105"]),
)
