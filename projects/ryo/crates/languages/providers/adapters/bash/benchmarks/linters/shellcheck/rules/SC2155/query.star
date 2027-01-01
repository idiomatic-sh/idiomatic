load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    a = child("variable-assignment")
    return select.ast("declaration-command").has(a.has(contains("command-substitution"))).emit(a)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2155"]),
)
