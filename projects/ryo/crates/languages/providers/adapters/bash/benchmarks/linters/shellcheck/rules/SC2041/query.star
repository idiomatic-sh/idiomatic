load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    s = field("value", "raw-string")
    return select.ast("for-statement").has(s).count(field("value"), 1).emit(s)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2041"]),
)
