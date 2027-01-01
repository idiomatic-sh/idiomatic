load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    b = child("block")
    return select.ast("call").has(field("target", "identifier", static_name = ["if", "unless"]), child("arguments").has(b.no(prior()))).emit(b)

QUERY = query(
    arm0(),
    suppress = suppress(["Credo.Check.Readability.ParenthesesInCondition"]),
)
