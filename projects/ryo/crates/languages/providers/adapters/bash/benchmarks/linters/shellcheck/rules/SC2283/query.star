load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    w = field("argument", "word", static_name = "=")
    return select.ast("command").has(w.first()).emit(w)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2283"]),
)
