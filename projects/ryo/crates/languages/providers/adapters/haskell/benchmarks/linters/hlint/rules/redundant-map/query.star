load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("apply").has(field("function", "variable", qualified_name = "Prelude.map"), field("argument", "variable", qualified_name = "Prelude.id")),
    suppress = suppress(["Redundant map"]),
)
