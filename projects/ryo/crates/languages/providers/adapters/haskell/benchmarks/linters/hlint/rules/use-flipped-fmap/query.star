load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("infix", op = ">>=").has(field("right-operand", "infix", op = ".").has(field("left-operand", "variable", qualified_name = ["Prelude.return", "Prelude.pure"]))),
    suppress = suppress(["Use <&>"]),
)
