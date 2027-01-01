load("haskell/hlint/hlint-directives.star", "suppress")

def arm0():
    x1 = field("left-operand")
    x2 = field("left-operand")
    return select.ast("infix", op = ">=").has(x1, field("right-operand", "infix", op = "&&").has(field("left-operand", "literal", string_decoded = "A"), field("right-operand", "infix", op = "<=").has(x2, field("right-operand", "literal", string_decoded = "Z")))).has(x1.expression_key.is_(x2.expression_key))

def arm1():
    x1 = field("left-operand")
    x2 = field("left-operand")
    return select.ast("infix", op = "&&").has(field("left-operand", "parens").has(field("expression", "infix", op = ">=").has(x1, field("right-operand", "literal", string_decoded = "A"))), field("right-operand", "parens").has(field("expression", "infix", op = "<=").has(x2, field("right-operand", "literal", string_decoded = "Z")))).has(x1.expression_key.is_(x2.expression_key))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["Use isAsciiUpper"]),
)
