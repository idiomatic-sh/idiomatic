load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("apply").has(field("function", "variable", qualified_name = "Prelude.flip"), field("argument", "prefix-id").has(child("operator", static_name = ">=>"))),
    suppress = suppress(["Use <=<"]),
)
