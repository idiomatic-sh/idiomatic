load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("infix").has(field("operator", "operator", static_name = ".~"), field("right-operand", "apply").has(field("function", "constructor", static_name = "Just"))),
    suppress = suppress(["Use ?~"]),
)
