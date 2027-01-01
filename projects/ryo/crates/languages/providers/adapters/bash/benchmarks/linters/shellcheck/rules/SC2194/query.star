load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    v = field("value", ["word", "raw-string"])
    return select.ast("case-statement").has(v).emit(v)

def arm1():
    v = field("value", "string")
    return select.ast("case-statement").has(v.no(contains(["simple-expansion", "expansion", "command-substitution", "arithmetic-expansion"]))).emit(v)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["SC2194"]),
)
