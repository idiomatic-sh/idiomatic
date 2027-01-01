load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("infix", op = ">>").has(field("right-operand", "apply").has(field("function", "variable", qualified_name = ["Prelude.pure", "Prelude.return"]), field("argument", "unit"))),
    suppress = suppress(["Use void"]),
)
