load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    c = select.ast("command")
    w = field("argument", "word")
    return c.has(w.has(child("word-lex", matches = r"^[*?]"))).no(field("argument", "word", static_name = "--")).has(c.static_name.is_(["rm", "mv", "cp", "chmod", "chown", "ls", "cat", "grep", "tar", "zip", "du", "wc", "head", "tail"])).emit(w)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2035"]),
)
