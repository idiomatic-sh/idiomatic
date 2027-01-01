load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("apply").has(field("function", "apply").has(field("function", "variable", qualified_name = "Prelude.maybe"), field("argument", "constructor", static_name = "Nothing")), field("argument", "constructor", static_name = "Just")),
    suppress = suppress(["Redundant maybe"]),
)
