load("go/revive/revive-directives.star", "suppress")

QUERY = query(
    select.ast("type-assertion-expression").has(parent("expression-list").has(parent(["short-var-declaration", "assignment-statement"]).has(field("left", "expression-list").count(child(), 1))).count(child(), 1)),
    suppress = suppress(["unchecked-type-assertion"]),
)
