load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = field("property", "identifier", text = ["all", "race", "any"])
    return select.ast("call-expression").has(field("callee", "member-expression").has(field("object", "identifier", through = ("ts-as-expression", "expression"), text = "Promise"), n).no(child("punctuator", text = "?.")), field("arguments", "array-expression", through = ("ts-as-expression", "expression")).no(child("punctuator", text = ",").has(prior("punctuator", matches = r"^[,\[]$")), field("elements", "spread-element")).count(field("elements"), 1)).no(child("punctuator", text = "?.")).count(field("arguments"), 1).emit(n)

QUERY = query(
    arm0(),
    suppress = suppress(["no-single-promise-in-promise-methods"]),
)
