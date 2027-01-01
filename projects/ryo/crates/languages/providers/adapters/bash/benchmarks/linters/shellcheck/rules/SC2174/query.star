load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    c = select.ast("command")
    return c.has(field("argument", "word").has(child("word-lex", matches = r"^-[A-Za-z]*p")), field("argument", "word").has(child("word-lex", matches = r"^-[A-Za-z]*m"))).has(c.static_name.is_("mkdir"))

QUERY = query(
    arm0(),
    suppress = suppress(["SC2174"]),
)
