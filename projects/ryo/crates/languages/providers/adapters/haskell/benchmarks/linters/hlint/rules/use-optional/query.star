load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("infix", op = "<|>").has(field("left-operand", "parens").has(field("expression", "infix", op = "<$>").has(field("left-operand", "constructor", static_name = "Just"))), field("right-operand", "apply").has(field("function", "variable", qualified_name = ["Prelude.pure", "Prelude.return"]), field("argument", "constructor", static_name = "Nothing"))),
    suppress = suppress(["Use optional"]),
)
