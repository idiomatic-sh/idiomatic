load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("apply").has(field("function", "apply").has(field("function", "variable", qualified_name = "Prelude.map"), field("argument", "parens").has(field("expression", "apply").has(field("function", "variable", qualified_name = "Prelude.uncurry")))), field("argument", "parens").has(field("expression", "apply").has(field("function", "apply").has(field("function", "variable", qualified_name = "Prelude.zip"))))),
    suppress = suppress(["Use zipWith"]),
)
