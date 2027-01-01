load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    [
        select.ast("apply").has(field("function", "apply").has(field("function", "variable", qualified_name = "Prelude.concatMap")), field("argument", "parens").has(field("expression", "apply").has(field("function", "apply").has(field("function", "variable", qualified_name = "Prelude.map"))))),
        select.ast("infix", op = ".").has(field("left-operand", "apply").has(field("function", "variable", qualified_name = "Prelude.concatMap")), field("right-operand", "apply").has(field("function", "variable", qualified_name = "Prelude.map"))),
    ],
    suppress = suppress(["Fuse concatMap/map"]),
)
