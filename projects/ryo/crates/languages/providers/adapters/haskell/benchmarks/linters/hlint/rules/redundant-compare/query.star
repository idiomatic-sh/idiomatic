load("haskell/hlint/hlint-directives.star", "suppress")

CMP_OPS = [
    "==",
    "/=",
    "<",
    "<=",
    ">",
    ">=",
]

QUERY = query(
    select.ast("infix", op = CMP_OPS).has(field("left-operand", "apply").has(field("function", "apply").has(field("function", "variable", qualified_name = "Prelude.compare"))), field("right-operand", "constructor", static_name = "EQ")),
    suppress = suppress(["Redundant compare"]),
)
