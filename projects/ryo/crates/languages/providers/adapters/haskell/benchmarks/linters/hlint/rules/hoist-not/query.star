load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("apply").has(field("function", "variable", qualified_name = ["Prelude.all", "Prelude.any"]), field("argument", "parens").has(field("expression", "infix", op = ".").has(field("left-operand", "variable", qualified_name = "Prelude.not")))),
    suppress = suppress(["Hoist not"]),
)
