load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("conditional").has(field("else", "apply").has(field("function", "variable", qualified_name = ["Prelude.pure", "Prelude.return"]), field("argument", "unit"))),
    suppress = suppress(["Use when"]),
)
