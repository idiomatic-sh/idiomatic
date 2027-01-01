load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    [
        select.ast("infix", op = "==").has(field("right-operand", "constructor", static_name = "Nothing")),
        select.ast("infix", op = "==").has(field("left-operand", "constructor", static_name = "Nothing")),
        select.ast("right-section", op = "==").has(field("right-operand", "constructor", static_name = "Nothing")),
    ],
    suppress = suppress(["Use isNothing"]),
)
