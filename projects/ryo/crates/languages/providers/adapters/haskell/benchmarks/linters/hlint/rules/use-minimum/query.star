load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    [
        select.ast("apply").has(field("function", "variable", qualified_name = "Prelude.head"), field("argument", "parens").has(field("expression", "apply").has(field("function", "variable", static_name = "sort")))),
        select.ast("apply").has(field("function", "variable", static_name = "minimumBy"), field("argument", "variable", qualified_name = "Prelude.compare")),
    ],
    suppress = suppress(["Use minimum"]),
)
