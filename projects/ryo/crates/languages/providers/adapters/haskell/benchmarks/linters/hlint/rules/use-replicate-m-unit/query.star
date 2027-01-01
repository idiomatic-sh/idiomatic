load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("apply").has(field("function", "variable", qualified_name = "Prelude.sequence_"), field("argument", "parens").has(field("expression", "apply").has(field("function", "apply").has(field("function", "variable", qualified_name = "Prelude.replicate"))))),
    suppress = suppress(["Use replicateM_"]),
)
