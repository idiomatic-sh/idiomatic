load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    [
        select.ast("infix", op = ">>=").has(field("right-operand", "variable", qualified_name = "Prelude.id")),
        select.ast("infix", op = "=<<").has(field("left-operand", "variable", qualified_name = "Prelude.id")),
    ],
    suppress = suppress(["Use join"]),
)
