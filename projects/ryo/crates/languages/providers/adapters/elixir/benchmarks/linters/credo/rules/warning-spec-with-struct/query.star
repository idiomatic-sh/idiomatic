load("elixir/credo/credo-directives.star", "suppress")

QUERY = query(
    select.ast("map").has(child("struct"), ancestor("unary-operator", op = "@", static_name = "spec")),
    suppress = suppress(["Credo.Check.Warning.SpecWithStruct"]),
)
