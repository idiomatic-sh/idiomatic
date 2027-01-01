load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    [
        select.ast("apply").has(field("function", "variable", qualified_name = "Prelude.any"), field("argument", "variable", qualified_name = "Prelude.id")),
        select.ast("apply").has(field("function", "apply").has(field("function", "variable", qualified_name = ["Prelude.foldr", "Prelude.foldl"]), field("argument", "prefix-id").has(child("operator", static_name = "||"))), field("argument", "constructor", static_name = "False")),
    ],
    suppress = suppress(["Use or"]),
)
