load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = field("expression", "new-expression")
    return select.ast("expression-statement").has(n.has(field("callee", "identifier", through = ("ts-as-expression", "expression"), text = "Error"))).no(child("punctuator", text = "(")).emit(n)

QUERY = query(
    arm0(),
    suppress = suppress(["missing-throw"]),
)
