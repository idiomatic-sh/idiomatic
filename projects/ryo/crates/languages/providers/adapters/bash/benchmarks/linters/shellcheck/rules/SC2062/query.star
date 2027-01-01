load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    c = select.ast("command")
    pat = field("argument", "word")
    return c.has(pat.has(child("word-lex", matches = r"[*?]")).first()).has(c.static_name.is_(["grep", "egrep", "fgrep"])).emit(pat)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2062"]),
)
