load("bash/shellcheck/shellcheck-directives.star", "suppress")

QUERY = query(
    select.ast("pipeline").has(
        child("command", static_name = "wc").has(
            prior(["pipe", "pipe-amp"]).prior("command", static_name = "echo"),
            field("argument", "word", static_name = ["-c", "-m"]),
        )
    ),
    suppress = suppress(["SC2000"]),
)
