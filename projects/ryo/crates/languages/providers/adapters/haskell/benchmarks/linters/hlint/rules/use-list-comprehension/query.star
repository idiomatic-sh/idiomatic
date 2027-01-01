load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    [
        select.ast("conditional").has(field("then", "list").count(field("element"), 1), field("else", "list").count(field("element"), 0)),
        select.ast("conditional").has(field("then", "list").count(field("element"), 0), field("else", "list").count(field("element"), 1)),
    ],
    suppress = suppress(["Use list comprehension"]),
)
