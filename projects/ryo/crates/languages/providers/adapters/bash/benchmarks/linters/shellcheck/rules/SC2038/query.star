load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    c1 = prior(["pipe", "pipe-amp"]).prior("command", static_name = "find").no(
        field("argument", "word", static_name = "-print0")
    )
    return select.ast("pipeline").has(
        child("command", static_name = "xargs").has(c1).no(
            field("argument", "word", static_name = ["-0", "--null"])
        )
    ).emit(c1)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2038"]),
)
