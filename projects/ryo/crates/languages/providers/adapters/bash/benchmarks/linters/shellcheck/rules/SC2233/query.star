load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    s = field("condition", "subshell")
    return select.ast(["if-statement", "while-statement"]).has(s).emit(s)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2233"]),
)
