load("typescript/oxlint/eslint-directives.star", "suppress")

QUERY = query(
    select.ast("unary-expression", op = "delete").has(field("argument", "identifier")).no(child("punctuator", text = "(")),
    suppress = suppress(["no-delete-var"]),
)
