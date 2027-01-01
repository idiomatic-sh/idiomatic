load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

QUERY = query(
    select.ast("case-expr").has(child("when-branch").has(field("result", "boolean-lit")), child("else-branch").has(field("result", "boolean-lit"))).count(child("when-branch"), 1),
    suppress = suppress(["ST02"]),
)
