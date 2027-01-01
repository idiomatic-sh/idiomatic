load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("apply").has(field("function", "apply").has(field("function", "variable", qualified_name = "Prelude.maybe"), field("argument", "list").count(field("element"), 0)), field("argument", "right-section", op = ":").has(field("right-operand", "list").count(field("element"), 0))),
    suppress = suppress(["Use maybeToList"]),
)
