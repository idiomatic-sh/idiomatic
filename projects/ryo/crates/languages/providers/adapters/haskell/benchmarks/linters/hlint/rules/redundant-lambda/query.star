load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("bind").has(field("name", "variable"), field("match", "match").has(field("expression", "lambda")).no(field("guards"))).no(field("binds")),
    suppress = suppress(["Redundant lambda"]),
)
