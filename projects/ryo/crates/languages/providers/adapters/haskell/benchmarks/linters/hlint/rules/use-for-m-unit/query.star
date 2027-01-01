load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("apply").has(field("function", "variable", qualified_name = "Prelude.flip"), field("argument", "variable", qualified_name = "Prelude.mapM_")),
    suppress = suppress(["Use forM_"]),
)
