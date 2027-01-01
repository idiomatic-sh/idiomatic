load("elixir/credo/credo-directives.star", "suppress")

QUERY = query(
    select.ast("unary-operator", op = ["!", "not"]).has(field("operand", "call", static_name = "is_nil", qualified_name = "Kernel.is_nil"), ancestor("binary-operator", op = "when")),
    suppress = suppress(["Credo.Check.Refactor.NegatedIsNil"]),
)
