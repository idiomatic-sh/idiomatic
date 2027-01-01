load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    c = select.ast("command")
    pat = field("argument", "string")
    return c.has(pat.has(child("string-content").has(child("string-content-lex", matches = r"^\*"))).first()).has(c.static_name.is_(["grep", "egrep"])).emit(pat)

def arm1():
    c = select.ast("command")
    pat = field("argument", "raw-string")
    return c.has(pat.has(child("raw-string-lex", matches = r"^'\*")).first()).has(c.static_name.is_(["grep", "egrep"])).emit(pat)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["SC2063"]),
)
