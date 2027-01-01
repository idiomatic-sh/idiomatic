load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    b = select.ast("binary-expression")
    l = field("left", "string")
    return b.has(l.has(child("string-content").has(child("string-content-lex", text = "x")).first(), child(["simple-expansion", "expansion"])), field("right", "string").has(child("string-content").has(child("string-content-lex", matches = r"^x")).first())).has(b.static_name.is_(["=", "==", "!="])).emit(l)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2268"]),
)
