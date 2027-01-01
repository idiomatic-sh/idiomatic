load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("apply").has(field("function", "apply").has(field("function", "variable", qualified_name = "Prelude.either"), field("argument", "parens").has(field("expression", "apply").has(field("function", "variable", qualified_name = "Prelude.const")))), field("argument", "variable", qualified_name = "Prelude.id")),
    suppress = suppress(["Use fromRight"]),
)
