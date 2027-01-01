load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = contains("return-statement", outside = ["function-declaration", "function-expression", "arrow-function-expression"])
    return select.ast(["method-definition", "property"]).has(child(["identifier-token", "keyword"], text = "set"), field("value", "function-expression").has(field("body", "block-statement").has(n.has(field("argument"))))).emit(n)

QUERY = query(
    arm0(),
    suppress = suppress(["no-setter-return"]),
)
