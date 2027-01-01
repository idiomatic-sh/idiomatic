load("elixir/credo/credo-directives.star", "suppress")

QUERY = query(
    select.ast("unary-operator", op = "@").has(field("operand", "call").has(field("target", "identifier", static_name = "impl"), child("arguments").has(child("boolean", static_name = "true")).count(child(), 1))),
    suppress = suppress(["Credo.Check.Readability.ImplTrue"]),
)
