load("elixir/credo/credo-directives.star", "suppress")

QUERY = query(
    select.ast("binary-operator", op = "++").has(field("right", "list").no(child("keywords")).count(child(), 1)).no(field("left", "list").count(child(), 1)),
    suppress = suppress(["Credo.Check.Refactor.AppendSingleItem"]),
)
