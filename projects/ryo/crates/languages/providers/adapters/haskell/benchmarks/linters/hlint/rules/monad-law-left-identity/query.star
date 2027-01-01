load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    [
        select.ast("infix", op = ">>=").has(field("left-operand", "apply").has(field("function", "variable", qualified_name = ["Prelude.return", "Prelude.pure"]))),
        select.ast("infix", op = "=<<").has(field("right-operand", "apply").has(field("function", "variable", qualified_name = ["Prelude.return", "Prelude.pure"]))),
    ],
    suppress = suppress(["Monad law, left identity"]),
)
