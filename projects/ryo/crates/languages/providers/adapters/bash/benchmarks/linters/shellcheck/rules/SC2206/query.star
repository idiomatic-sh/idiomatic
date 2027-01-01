load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    e = child("simple-expansion")
    return select.ast("array").has(e.has(child("variable-name"))).emit(e)

def arm1():
    e = child("command-substitution")
    return select.ast("array").has(e).emit(e)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["SC2206"]),
)
