load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    z = field("argument", "literal")
    return select.ast("binary-expression", op = ["==", "===", "!=", "!==", "<", "<=", ">", ">="]).has(child("unary-expression", op = "-").has(z).no(child("punctuator", text = "("))).has(z.numeric_value.is_(0))

QUERY = query(
    arm0(),
    suppress = suppress(["no-compare-neg-zero"]),
)
