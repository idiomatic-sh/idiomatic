load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    [
        select.ast("infix", op = "/=").has(field("right-operand", "constructor", static_name = ["True", "False"])),
        select.ast("infix", op = "/=").has(field("left-operand", "constructor", static_name = ["True", "False"])),
    ],
    suppress = suppress(["Redundant /="]),
)
