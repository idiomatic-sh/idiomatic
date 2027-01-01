load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = child("punctuator", text = ",")
    return select.ast("array-expression").has(n.has(prior("punctuator", text = [",", "["])).first()).emit(n).span(n.start, n.start)

QUERY = query(
    arm0(),
    suppress = suppress(["no-sparse-arrays"]),
)
