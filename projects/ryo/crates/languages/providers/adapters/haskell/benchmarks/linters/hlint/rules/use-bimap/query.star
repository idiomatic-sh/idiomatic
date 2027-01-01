load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    [
        select.ast("apply").has(field("function", "apply").has(field("function", "variable", static_name = "first")), field("argument", "parens").has(field("expression", "apply").has(field("function", "apply").has(field("function", "variable", static_name = "second"))))),
        select.ast("apply").has(field("function", "apply").has(field("function", "variable", static_name = "second")), field("argument", "parens").has(field("expression", "apply").has(field("function", "apply").has(field("function", "variable", static_name = "first"))))),
    ],
    suppress = suppress(["Use bimap"]),
)
