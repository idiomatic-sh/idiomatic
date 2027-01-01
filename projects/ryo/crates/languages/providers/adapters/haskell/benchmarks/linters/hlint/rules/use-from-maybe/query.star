load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("apply").has(field("function", "apply").has(field("function", "variable", qualified_name = "Prelude.maybe")), field("argument", "variable", qualified_name = "Prelude.id")),
    suppress = suppress(["Use fromMaybe"]),
)
