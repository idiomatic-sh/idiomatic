load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("apply").has(field("function", "variable", static_name = "second"), field("argument", "variable", qualified_name = "Prelude.id")),
    suppress = suppress(["Redundant second"]),
)
