load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    [
        select.ast("apply").has(field("function", "variable", static_name = "catMaybes"), field("argument", "parens").has(field("expression", "apply").has(field("function", "variable", static_name = "nubOrd")))),
        select.ast("infix", op = "$").has(field("left-operand", "variable", static_name = "catMaybes"), field("right-operand", "apply").has(field("function", "variable", static_name = "nubOrd"))),
    ],
    suppress = suppress(["Move nubOrd out"]),
)
