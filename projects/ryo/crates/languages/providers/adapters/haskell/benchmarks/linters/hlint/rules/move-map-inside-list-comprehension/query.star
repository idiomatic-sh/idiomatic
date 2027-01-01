load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("apply").has(field("function", "apply").has(field("function", "variable", qualified_name = "Prelude.map")), field("argument", "list-comprehension")),
    suppress = suppress(["Move map inside list comprehension"]),
)
