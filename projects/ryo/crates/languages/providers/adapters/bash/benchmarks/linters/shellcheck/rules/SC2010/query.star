load("bash/shellcheck/shellcheck-directives.star", "suppress")

QUERY = query(
    select.ast("pipeline").has(
        child("command", static_name = ["grep", "egrep", "fgrep"]).has(
            prior(["pipe", "pipe-amp"]).prior("command", static_name = "ls")
        )
    ),
    suppress = suppress(["SC2010"]),
)
