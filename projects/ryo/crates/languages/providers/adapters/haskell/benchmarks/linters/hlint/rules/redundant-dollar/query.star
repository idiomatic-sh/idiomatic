load("haskell/hlint/hlint-directives.star", "suppress")

def arm0():
    op = field("operator", "operator")
    return select.ast("infix", op = "$").has(op, field("right-operand", ["variable", "constructor", "literal", "list", "tuple", "unit", "qualified"])).emit(op)

QUERY = query(
    arm0(),
    suppress = suppress(["Redundant $"]),
)
