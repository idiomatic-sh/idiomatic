load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    [
        select.ast("apply").has(field("function", "apply").has(field("function", "variable", qualified_name = "Prelude.map"), field("argument", "variable", static_name = "fromJust")), field("argument", "parens").has(field("expression", "apply").has(field("function", "apply").has(field("function", "variable", qualified_name = "Prelude.filter"), field("argument", "variable", static_name = "isJust"))))),
        select.ast("apply").has(field("function", "variable", static_name = "mapMaybe"), field("argument", "variable", qualified_name = "Prelude.id")),
    ],
    suppress = suppress(["Use catMaybes"]),
)
