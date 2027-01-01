load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("apply").has(field("function", "variable", static_name = "fold"), field("argument", "parens").has(field("expression", "infix", op = ["<$>", "<&>"]))),
    suppress = suppress(["Use foldMap"]),
)
