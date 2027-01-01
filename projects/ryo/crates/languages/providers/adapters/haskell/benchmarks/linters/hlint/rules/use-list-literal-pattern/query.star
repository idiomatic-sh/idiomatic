load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("infix", op = ":").has(ancestor(["patterns", "alternative"]), field("right-operand", "list").count(field("element"), 0)),
    suppress = suppress(["Use list literal pattern"]),
)
