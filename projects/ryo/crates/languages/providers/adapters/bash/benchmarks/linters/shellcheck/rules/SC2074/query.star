load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    b = child("binary-expression", static_name = "=~")
    return select.ast("test-command").has(child("l-bracket"), b).emit(b)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2074"]),
)
