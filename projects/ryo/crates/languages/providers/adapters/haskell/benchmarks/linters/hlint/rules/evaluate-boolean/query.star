load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    [
        select.ast("apply").has(field("function", "variable", qualified_name = "Prelude.not"), field("argument", "constructor", static_name = ["True", "False"])),
        select.ast("infix", op = ["&&", "||"]).has(field("left-operand", "constructor", static_name = ["True", "False"])),
    ],
    suppress = suppress(["Evaluate"]),
)
