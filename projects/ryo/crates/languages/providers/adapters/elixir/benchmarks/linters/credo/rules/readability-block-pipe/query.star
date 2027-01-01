load("elixir/credo/credo-directives.star", "suppress")

QUERY = query(
    select.ast("binary-operator", op = "|>").has(field("right", "call").has(child("do-block"))),
    suppress = suppress(["Credo.Check.Readability.BlockPipe"]),
)
