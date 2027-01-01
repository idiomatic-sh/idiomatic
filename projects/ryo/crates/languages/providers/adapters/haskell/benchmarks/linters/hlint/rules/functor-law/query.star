load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    [
        select.ast("apply").has(field("function", "apply").has(field("function", "variable", qualified_name = "Prelude.fmap")), field("argument", "parens").has(field("expression", "apply").has(field("function", "apply").has(field("function", "variable", qualified_name = "Prelude.fmap"))))),
        select.ast("apply").has(field("function", "variable", qualified_name = "Prelude.fmap"), field("argument", "variable", qualified_name = "Prelude.id")),
    ],
    suppress = suppress(["Functor law"]),
)
