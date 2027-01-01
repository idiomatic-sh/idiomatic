load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    c1 = prior(["pipe", "pipe-amp"]).prior("command", static_name = "ls")
    return select.ast("pipeline").has(
        child("command", static_name = not_(["grep", "egrep", "fgrep"])).has(c1)
    ).emit(c1)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2012"]),
)
