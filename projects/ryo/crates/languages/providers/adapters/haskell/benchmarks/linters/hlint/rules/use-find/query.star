load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    [
        select.ast("apply").has(field("function", "variable", static_name = "listToMaybe"), field("argument", "parens").has(field("expression", "apply").has(field("function", "apply").has(field("function", "variable", qualified_name = "Prelude.filter"))))),
        select.ast("infix", op = "$").has(field("left-operand", "variable", static_name = "listToMaybe"), field("right-operand", "apply").has(field("function", "apply").has(field("function", "variable", qualified_name = "Prelude.filter")))),
    ],
    suppress = suppress(["Use find"]),
)
