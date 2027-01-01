load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    [
        select.ast("apply").has(field("function", "variable", static_name = "findIndices"), field("argument", "right-section", op = "==")),
        select.ast("apply").has(field("function", "variable", static_name = "findIndices"), field("argument", "left-section", op = "==")),
    ],
    suppress = suppress(["Use elemIndices"]),
)
