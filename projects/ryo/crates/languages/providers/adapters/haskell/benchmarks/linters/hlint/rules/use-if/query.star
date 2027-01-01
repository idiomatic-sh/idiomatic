load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("case").has(field("alternatives", "alternatives").has(field("alternative", "alternative").has(field("pattern", "constructor", static_name = "True"), field("match", "match").no(field("guards"))), field("alternative", "alternative").has(field("pattern", "constructor", static_name = "False"), field("match", "match").no(field("guards")))).count(field("alternative"), 2)),
    suppress = suppress(["Use if"]),
)
