load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    c = select.ast("command")
    return c.no(field("argument", "word").has(child("word-lex", matches = r"^-[A-Za-z]*r"))).has(c.static_name.is_("read"))

QUERY = query(
    arm0(),
    suppress = suppress(["SC2162"]),
)
