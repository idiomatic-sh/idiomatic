load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    [
        select.ast("apply").has(field("function", "variable", static_name = "foldMap"), field("argument", "variable", qualified_name = "Prelude.id")),
        select.ast("apply").has(field("function", "apply").has(field("function", "variable", qualified_name = "Prelude.foldr"), field("argument", "variable", static_name = "mappend")), field("argument", "variable", static_name = "mempty")),
    ],
    suppress = suppress(["Use fold"]),
)
