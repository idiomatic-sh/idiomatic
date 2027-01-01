load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("infix", op = "++").has(field("left-operand", "list").count(field("element"), 1)),
    suppress = suppress(["Use :"]),
)
