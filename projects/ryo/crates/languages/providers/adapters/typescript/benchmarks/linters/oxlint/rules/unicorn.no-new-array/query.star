load("typescript/oxlint/eslint-directives.star", "suppress")

QUERY = query(
    select.ast("new-expression").has(field("callee", "identifier", text = "Array"), field("arguments", not_(["array-expression", "object-expression", "function-expression", "arrow-function-expression"]))).count(child("punctuator", text = "("), 1).count(field("arguments"), 1),
    suppress = suppress(["no-new-array"]),
)
