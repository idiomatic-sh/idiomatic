load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = field("left", "unary-expression", op = "!")
    return select.ast("binary-expression", op = ["in", "instanceof"]).has(n).emit(n)

QUERY = query(
    arm0(),
    suppress = suppress(["no-unsafe-negation"]),
)
