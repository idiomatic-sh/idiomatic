load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    w = child("word")
    return select.ast("unary-expression").has(field("operator", "test-operator", static_name = ["-e", "-f", "-d", "-r", "-w", "-x", "-s", "-L", "-h"]), w.has(child("word-lex", matches = r"[*?]"))).emit(w)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2144"]),
)
