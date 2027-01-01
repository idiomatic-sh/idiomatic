load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("apply").has(field("function", "apply").has(field("function", "variable", qualified_name = "Prelude.flip"), field("argument", ["variable", "qualified", "prefix-id"]))),
    suppress = suppress(["Use section"]),
)
