load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    w = field("value", "word")
    return select.ast("for-statement").has(w.has(child("word-lex", matches = not_(r"[*?\[]")))).count(field("value"), 1).emit(w)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2043"]),
)
