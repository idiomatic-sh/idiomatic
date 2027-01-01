load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("infix", op = "<*>").has(field("left-operand", "apply").has(field("function", "variable", qualified_name = ["Prelude.pure", "Prelude.return"]))),
    suppress = suppress(["Use <$>"]),
)
