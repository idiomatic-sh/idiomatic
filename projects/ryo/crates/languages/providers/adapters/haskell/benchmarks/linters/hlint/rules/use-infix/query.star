load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    select.ast("apply").has(field("function", "apply").has(field("function", "variable", static_name = ["elem", "notElem", "isPrefixOf", "isSuffixOf", "isInfixOf"]))),
    suppress = suppress(["Use infix"]),
)
