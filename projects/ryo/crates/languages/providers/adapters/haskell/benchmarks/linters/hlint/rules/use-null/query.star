load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    [
        select.ast("infix", op = ["==", "/=", ">"]).has(field("left-operand", "apply").has(field("function", "variable", qualified_name = "Prelude.length")), field("right-operand", "literal", numeric_value = 0)),
        select.ast("infix", op = ["==", "/=", "<"]).has(field("left-operand", "literal", numeric_value = 0), field("right-operand", "apply").has(field("function", "variable", qualified_name = "Prelude.length"))),
        select.ast("infix", op = "==").has(field("right-operand", "list").count(field("element"), 0)),
        select.ast("infix", op = "==").has(field("left-operand", "list").count(field("element"), 0)),
    ],
    suppress = suppress(["Use null"]),
)
