load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("apply").has(field("function", "apply").has(field("function", "variable", qualified_name = ["Prelude.foldr", "Prelude.foldl", "Prelude.foldl'"]), field("argument", "prefix-id").has(child("operator", static_name = "*"))), field("argument", "literal", numeric_value = 1)),
    suppress = suppress(["Use product"]),
)
