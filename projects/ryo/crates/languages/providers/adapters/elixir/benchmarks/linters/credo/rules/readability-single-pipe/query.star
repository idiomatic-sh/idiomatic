load("elixir/credo/credo-directives.star", "suppress")

QUERY = query(
    select.ast("binary-operator", op = "|>").no(field("left", "binary-operator", op = "|>"), parent("binary-operator", op = "|>")),
    suppress = suppress(["Credo.Check.Readability.SinglePipe"]),
)
