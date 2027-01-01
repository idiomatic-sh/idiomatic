load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    cs = child("command-substitution")
    return select.ast("command").has(field("name", "command-name").has(cs)).emit(cs)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2091"]),
)
