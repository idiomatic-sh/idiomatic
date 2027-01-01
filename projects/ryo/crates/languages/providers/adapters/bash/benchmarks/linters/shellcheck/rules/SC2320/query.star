load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    e = contains("simple-expansion", static_name = "?")
    return select.ast("list").has(
        child().has(
            prior(["and-and", "or-or"]).prior("command", static_name = ["echo", "printf"]),
            e,
        )
    ).emit(e)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2320"]),
)
