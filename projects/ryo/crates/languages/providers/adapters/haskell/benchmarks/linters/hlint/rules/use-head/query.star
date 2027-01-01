load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("infix", op = "!!").has(field("right-operand", "literal", numeric_value = 0)),
    suppress = suppress(["Use head"]),
)
