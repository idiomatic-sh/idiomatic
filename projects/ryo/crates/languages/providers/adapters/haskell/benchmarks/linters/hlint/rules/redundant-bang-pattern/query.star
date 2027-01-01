load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    [
        select.ast("strict").has(field("pattern", "parens").has(field("pattern", "apply").has(field("function", "constructor")))),
        select.ast("strict").has(field("pattern", "constructor")),
    ],
    suppress = suppress(["Redundant bang pattern"]),
)
