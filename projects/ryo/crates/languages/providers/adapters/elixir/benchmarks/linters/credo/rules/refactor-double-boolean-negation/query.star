load("elixir/credo/credo-directives.star", "suppress")

QUERY = query(
    select.ast("unary-operator", op = ["!", "not"]).has(field("operand", "unary-operator", op = ["!", "not"])),
    suppress = suppress(["Credo.Check.Refactor.DoubleBooleanNegation"]),
)
