load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("case").has(field("alternatives", "alternatives").has(field("alternative", "alternative").has(field("pattern", "wildcard"), field("match", "match").no(field("guards")))).count(field("alternative"), 1)),
    suppress = suppress(["Redundant case"]),
)
