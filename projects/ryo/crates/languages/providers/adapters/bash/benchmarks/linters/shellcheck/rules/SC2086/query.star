load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    e = field("argument", "simple-expansion")
    return select.ast("command").has(e.has(child("variable-name"))).emit(e)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2086"]),
)
