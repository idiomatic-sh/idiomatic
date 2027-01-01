load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    s = contains("subscript")
    return select.ast("unset-command").has(s).emit(s)

def arm1():
    arg = child(["word", "concatenation"])
    return select.ast("unset-command").has(arg.has(contains("word-lex", matches = r"[\[*?]"))).emit(arg)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["SC2184"]),
)
