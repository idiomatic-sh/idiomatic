load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    c = select.ast("command")
    return c.has(field("argument", "word").has(child("word-lex", matches = r"^[A-Za-z_][A-Za-z0-9_]*="))).has(c.static_name.is_("set"))

QUERY = query(
    arm0(),
    suppress = suppress(["SC2121"]),
)
