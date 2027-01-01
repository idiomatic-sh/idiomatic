load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    [
        select.ast("infix", op = "==").has(field("left-operand", "apply").has(field("function", "apply").has(field("function", "variable", qualified_name = ["Prelude.mod", "Prelude.rem"])), field("argument", "literal", numeric_value = 2)), field("right-operand", "literal", numeric_value = 0)),
        select.ast("infix", op = "==").has(field("left-operand", "literal", numeric_value = 0), field("right-operand", "apply").has(field("function", "apply").has(field("function", "variable", qualified_name = ["Prelude.mod", "Prelude.rem"])), field("argument", "literal", numeric_value = 2))),
    ],
    suppress = suppress(["Use even"]),
)
