load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("bind").has(parent("do"), field("expression", "apply").has(field("function", "variable", qualified_name = ["Prelude.return", "Prelude.pure"]))),
    suppress = suppress(["Use let"]),
)
