load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = child(["keyword", "identifier-token"], text = "await")
    return select.ast("call-expression").has(field("callee", "member-expression").has(field("object", "identifier", text = "Promise"), field("property", "identifier", text = ["all", "allSettled", "race", "any"])).no(child("punctuator", text = "?.")), field("arguments", "array-expression").has(field("elements", "await-expression").has(n))).no(child("punctuator", text = "?.")).count(field("arguments"), 1).emit(n)

QUERY = query(
    arm0(),
    suppress = suppress(["no-await-in-promise-methods"]),
)
