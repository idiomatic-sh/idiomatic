load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    [
        select.ast("function").has(field("match", "match").has(field("expression", "conditional").has(field("else", "conditional"))).no(field("guards"))),
        select.ast("bind").has(field("match", "match").has(field("expression", "conditional").has(field("else", "conditional"))).no(field("guards"))),
    ],
    suppress = suppress(["Use guards"]),
)
