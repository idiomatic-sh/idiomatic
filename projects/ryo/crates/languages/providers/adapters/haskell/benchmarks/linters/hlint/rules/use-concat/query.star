load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    [
        select.ast("apply").has(field("function", "apply").has(field("function", "variable", qualified_name = "Prelude.foldr"), field("argument", "prefix-id").has(child("operator", static_name = "++"))), field("argument", "list").count(field("element"), 0)),
        select.ast("apply").has(field("function", "apply").has(field("function", "variable", qualified_name = "Prelude.foldr"), field("argument", "prefix-id").has(child("operator", static_name = "++"))), field("argument", "literal", string_decoded = "")),
    ],
    suppress = suppress(["Use concat"]),
)
