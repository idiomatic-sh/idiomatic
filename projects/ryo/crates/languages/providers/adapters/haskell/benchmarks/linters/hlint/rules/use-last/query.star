load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    [
        select.ast("apply").has(field("function", "variable", qualified_name = "Prelude.head"), field("argument", "parens").has(field("expression", "apply").has(field("function", "variable", qualified_name = "Prelude.reverse")))),
        select.ast("infix", op = ".").has(field("left-operand", "variable", qualified_name = "Prelude.head"), field("right-operand", "variable", qualified_name = "Prelude.reverse")),
        select.ast("infix", op = "$").has(field("left-operand", "variable", qualified_name = "Prelude.head"), field("right-operand", "apply").has(field("function", "variable", qualified_name = "Prelude.reverse"))),
    ],
    suppress = suppress(["Use last"]),
)
