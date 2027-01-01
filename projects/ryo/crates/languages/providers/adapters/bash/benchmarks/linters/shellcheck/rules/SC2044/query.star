load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    cs = field("value", "command-substitution")
    return select.ast("for-statement").has(cs.has(child("command", static_name = "find"))).emit(cs)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2044"]),
)
