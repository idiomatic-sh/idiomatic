load("typescript/oxlint/eslint-directives.star", "suppress")

QUERY = query(
    [
        select.ast("expression-statement").has(field("expression", ["identifier", "member-expression", "binary-expression", "logical-expression", "conditional-expression", "tagged-template-expression", "array-expression", "object-expression", "template-literal", "function-expression", "arrow-function-expression", "this-expression", "sequence-expression", "class-expression", "meta-property", "ts-instantiation-expression"])),
        select.ast("expression-statement").has(field("expression", "unary-expression").has(field("operator", ["punctuator", "keyword"], matches = not_(r"^(void|delete)$")))),
        select.ast("expression-statement").has(field("expression", "literal"), after().first()),
        select.ast("expression-statement").has(field("expression", "chain-expression").has(field("expression", ["member-expression", "ts-non-null-expression"]))),
        select.ast("expression-statement").has(field("expression", ["ts-as-expression", "ts-non-null-expression"]).has(field("expression", ["identifier", "member-expression", "chain-expression"]))),
        select.ast("expression-statement").has(field("expression", "literal").no(child("string"))),
        select.ast("expression-statement").has(field("expression", "literal"), child("punctuator", text = "(")),
    ],
    suppress = suppress(["no-unused-expressions"]),
)
