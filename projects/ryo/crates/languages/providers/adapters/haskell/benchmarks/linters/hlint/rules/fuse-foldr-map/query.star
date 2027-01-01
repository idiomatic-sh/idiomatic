load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("apply").has(field("function", "apply").has(field("function", "apply").has(field("function", "variable", qualified_name = "Prelude.foldr"))), field("argument", "parens").has(field("expression", "apply").has(field("function", "apply").has(field("function", "variable", qualified_name = "Prelude.map"))))),
    suppress = suppress(["Fuse foldr/map"]),
)
