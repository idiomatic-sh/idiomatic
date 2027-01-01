load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("apply").has(field("function", "variable", qualified_name = "Prelude.reverse"), field("argument", "parens").has(field("expression", "apply").has(field("function", "variable", qualified_name = "Prelude.tail"), field("argument", "parens").has(field("expression", "apply").has(field("function", "variable", qualified_name = "Prelude.reverse")))))),
    suppress = suppress(["Use init"]),
)
