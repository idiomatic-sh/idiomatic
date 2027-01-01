load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("lambda").has(field("patterns", "patterns").has(child("wildcard")).count(child(), 1)),
    suppress = suppress(["Use const"]),
)
