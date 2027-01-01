load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    c = prior("command", static_name = "exec").has(field("argument"))
    return select.ast("command", static_name = not_(["echo", "printf"])).has(c).emit(c)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2093"]),
)
