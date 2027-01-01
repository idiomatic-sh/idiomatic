load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("apply").has(field("function", "apply").has(field("function", "variable", qualified_name = "Prelude.take")), field("argument", "parens").has(field("expression", "apply").has(field("function", "variable", qualified_name = "Prelude.repeat")))),
    suppress = suppress(["Use replicate"]),
)
