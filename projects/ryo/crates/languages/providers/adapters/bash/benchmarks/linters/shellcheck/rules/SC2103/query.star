load("bash/shellcheck/shellcheck-directives.star", "suppress")

QUERY = query(
    select.ast("command", static_name = "cd").has(
        parent("do-group"),
        field("argument", "word", static_name = ["..", "-"]),
        after_same("static_name", "command"),
    ),
    suppress = suppress(["SC2103"]),
)
