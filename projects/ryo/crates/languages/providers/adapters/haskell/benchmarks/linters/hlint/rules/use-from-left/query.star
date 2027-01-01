load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("apply").has(field("function", "apply").has(field("function", "variable", qualified_name = "Prelude.either"), field("argument", "variable", qualified_name = "Prelude.id")), field("argument", "parens").has(field("expression", "apply").has(field("function", "variable", qualified_name = "Prelude.const")))),
    suppress = suppress(["Use fromLeft"]),
)
