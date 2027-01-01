load("haskell/hlint/hlint-directives.star", "suppress")

QUERY = query(
    [
        select.ast("guards").has(parent("match").no(after("match"), before("match")), field("guard", "boolean").has(child("variable", qualified_name = "Prelude.otherwise"))).count(field("guard"), 1),
        select.ast("guards").has(parent("match").no(after("match"), before("match")), field("guard", "boolean").has(child("constructor", static_name = "True"))).count(field("guard"), 1),
    ],
    suppress = suppress(["Redundant guard"]),
)
