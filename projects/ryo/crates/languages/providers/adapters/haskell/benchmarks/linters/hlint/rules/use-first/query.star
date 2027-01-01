load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    [
        select.ast("infix", op = "***").has(field("right-operand", "variable", qualified_name = "Prelude.id")),
        select.ast("apply").has(field("function", "apply").has(field("function", "variable", static_name = "bimap")), field("argument", "variable", qualified_name = "Prelude.id")),
    ],
    suppress = suppress(["Use first"]),
)
