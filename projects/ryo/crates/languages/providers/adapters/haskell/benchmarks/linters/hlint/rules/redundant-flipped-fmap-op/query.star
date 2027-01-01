load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("infix").has(field("operator", "operator", static_name = "<&>"), field("left-operand", "apply").has(field("function", "variable", static_name = "asks"))),
    suppress = suppress(["Redundant <&>"]),
)
