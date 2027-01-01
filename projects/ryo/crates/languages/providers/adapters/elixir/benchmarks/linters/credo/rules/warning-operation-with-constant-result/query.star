load("elixir/credo/credo-directives.star", "suppress")

QUERY = query(
    [
        select.ast("binary-operator", op = "*").has(field("right", "integer", numeric_value = 0)),
        select.ast("binary-operator", op = "*").has(field("right", "integer", numeric_value = 1)),
    ],
    suppress = suppress(["Credo.Check.Warning.OperationWithConstantResult"]),
)
