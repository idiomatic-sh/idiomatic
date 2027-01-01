load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    neg = child("unary-operator", op = ["!", "not"])
    return select.ast("call").has(field("target", "identifier", static_name = "unless"), child("arguments").has(neg.no(prior()))).no(parent("unary-operator", op = "@")).emit(neg)

QUERY = query(
    arm0(),
    suppress = suppress(["Credo.Check.Refactor.NegatedConditionsInUnless"]),
)
