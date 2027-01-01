load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("apply").has(field("function", "variable", qualified_name = "Prelude.flip"), field("argument", "variable", static_name = "traverse_")),
    suppress = suppress(["Use for_"]),
)
