load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    s = child("subshell")
    return select.ast("list").has(s.has(child(["list", "test-command"]))).emit(s)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2235"]),
)
