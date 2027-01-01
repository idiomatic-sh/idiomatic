load("typescript/oxlint/eslint-directives.star", "suppress")

QUERY = query(
    select.ast("spread-element").has(field("argument", "logical-expression", op = ["||", "??"]).has(field("right", "object-expression").no(field("properties"))), parent("object-expression")),
    suppress = suppress(["no-useless-fallback-in-spread"]),
)
