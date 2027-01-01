load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    [
        select.ast("infix", op = [".", "$"]).has(field("left-operand", "variable", qualified_name = "Prelude.reverse"), field("right-operand", "apply").has(field("function", "variable", static_name = "sortOn"))),
        select.ast("apply").has(field("function", "variable", qualified_name = "Prelude.reverse"), field("argument", "parens").has(field("expression", "apply").has(field("function", "apply").has(field("function", "variable", static_name = "sortOn"))))),
    ],
    suppress = suppress(["Avoid reverse"]),
)
