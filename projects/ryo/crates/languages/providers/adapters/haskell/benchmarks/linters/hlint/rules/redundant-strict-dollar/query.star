load("haskell/hlint/hlint-directives.star", "suppress")

def arm0():
    op = field("operator", "operator")
    return select.ast("infix", op = "$!").has(op, field("right-operand", ["tuple", "list", "unit", "literal", "constructor", "lambda"])).emit(op)

QUERY = query(
    arm0(),
    suppress = suppress(["Redundant $!"]),
)
