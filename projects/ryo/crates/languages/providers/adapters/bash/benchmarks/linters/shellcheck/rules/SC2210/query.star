load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    r = select.ast("file-redirect")
    d = field("destination", "number")
    return r.has(d).has(r.static_name.is_([">", "<", ">>"])).emit(d)

def arm1():
    r = select.ast("file-redirect")
    w = field("destination", "word")
    return r.has(w.has(child("word-lex", matches = r"^[0-9]+$"))).has(r.static_name.is_([">", "<", ">>"])).emit(w)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["SC2210"]),
)
