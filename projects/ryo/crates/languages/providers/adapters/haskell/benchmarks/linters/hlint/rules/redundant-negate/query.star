load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("apply").has(field("function", "variable", qualified_name = "Prelude.negate"), field("argument", "parens").has(field("expression", "apply").has(field("function", "variable", qualified_name = "Prelude.negate")))),
    suppress = suppress(["Redundant negate"]),
)
