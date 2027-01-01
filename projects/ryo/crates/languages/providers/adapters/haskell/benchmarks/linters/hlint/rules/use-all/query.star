load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    [
        select.ast("apply").has(field("function", "variable", qualified_name = "Prelude.and"), field("argument", "parens").has(field("expression", "apply").has(field("function", "apply").has(field("function", "variable", qualified_name = "Prelude.map"))))),
        select.ast("apply").has(field("function", "variable", qualified_name = "Prelude.null"), field("argument", "parens").has(field("expression", "apply").has(field("function", "variable", qualified_name = "Prelude.concat")))),
    ],
    suppress = suppress(["Use all"]),
)
