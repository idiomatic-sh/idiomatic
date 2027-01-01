load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    c = select.ast("command")
    e = field("argument", "expansion", op = [":=", "="])
    return c.has(e).has(c.static_name.is_(":")).emit(e)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2223"]),
)
