load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    [
        select.ast("conditional").has(field("then", "apply").has(field("function", "variable", qualified_name = ["Prelude.pure", "Prelude.return"]), field("argument", "unit"))),
        select.ast("apply").has(field("function", "variable", static_name = "when"), field("argument", "parens").has(field("expression", "apply").has(field("function", "variable", qualified_name = "Prelude.not")))),
    ],
    suppress = suppress(["Use unless"]),
)
