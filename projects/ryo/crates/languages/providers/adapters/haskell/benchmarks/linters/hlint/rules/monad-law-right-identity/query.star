load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    [
        select.ast("infix", op = ">>=").has(field("right-operand", "variable", qualified_name = ["Prelude.return", "Prelude.pure"])),
        select.ast("infix", op = "=<<").has(field("left-operand", "variable", qualified_name = ["Prelude.return", "Prelude.pure"])),
    ],
    suppress = suppress(["Monad law, right identity"]),
)
