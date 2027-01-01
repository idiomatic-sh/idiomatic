load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    [
        select.ast("apply").has(field("function", "variable", qualified_name = "Prelude.sequenceA"), field("argument", "parens").has(field("expression", "apply").has(field("function", "apply").has(field("function", "variable", qualified_name = "Prelude.map"))))),
        select.ast("apply").has(field("function", "variable", qualified_name = "Prelude.sequenceA"), field("argument", "parens").has(field("expression", "infix", op = "<$>"))),
    ],
    suppress = suppress(["Use traverse"]),
)
