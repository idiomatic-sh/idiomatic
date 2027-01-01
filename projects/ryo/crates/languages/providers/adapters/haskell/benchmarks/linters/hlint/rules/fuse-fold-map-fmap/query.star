load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    [
        select.ast("infix", op = ".").has(field("left-operand", "apply").has(field("function", "variable", qualified_name = "Prelude.foldMap")), field("right-operand", "apply").has(field("function", "variable", qualified_name = ["Prelude.fmap", "Prelude.map"]))),
        select.ast("apply").has(field("function", "apply").has(field("function", "variable", qualified_name = "Prelude.foldMap")), field("argument", "parens").has(field("expression", "apply").has(field("function", "apply").has(field("function", "variable", qualified_name = ["Prelude.fmap", "Prelude.map"]))))),
    ],
    suppress = suppress(["Fuse foldMap/fmap"]),
)
