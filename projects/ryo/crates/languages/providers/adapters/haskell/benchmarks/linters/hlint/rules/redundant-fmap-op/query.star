load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    [
        select.ast("infix", op = ">>=").has(field("left-operand", "parens").has(field("expression", "infix", op = "<$>"))),
        select.ast("infix", op = ">>=").has(field("left-operand", "infix", op = "<$>")),
    ],
    suppress = suppress(["Redundant <$>"]),
)
