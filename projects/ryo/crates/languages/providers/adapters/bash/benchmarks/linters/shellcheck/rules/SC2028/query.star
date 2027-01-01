load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    c = select.ast("command")
    return c.has(field("argument", "string").has(child("string-content").has(child("string-content-lex", matches = r"\\[ntr]")))).no(field("argument", "word", static_name = ["-e", "-ne", "-en"])).has(c.static_name.is_("echo"))

QUERY = query(
    arm0(),
    suppress = suppress(["SC2028"]),
)
