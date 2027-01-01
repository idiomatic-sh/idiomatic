load("elixir/credo/credo-directives.star", "suppress")

QUERY = query(
    select.ast("call").has(field("target", "identifier", static_name = "with"), child("arguments").count(child("binary-operator", op = "<-"), 1), child("do-block").has(child("else-block"))),
    suppress = suppress(["Credo.Check.Readability.WithSingleClause"]),
)
