load("bash/shellcheck/shellcheck-directives.star", "suppress")

QUERY = query(
    select.ast("pipeline").has(
        child("command", static_name = "wc").has(
            field("argument", "word", static_name = "-l"),
            prior(["pipe", "pipe-amp"]).prior("command", static_name = ["grep", "egrep", "fgrep"]),
        )
    ),
    suppress = suppress(["SC2126"]),
)
