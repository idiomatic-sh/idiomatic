load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    d = child("dot")
    return select.ast("call").has(field("target", "identifier", static_name = "alias"), child("arguments").has(d.has(field("right", "tuple")))).emit(d)

QUERY = query(
    arm0(),
    suppress = suppress(["Credo.Check.Readability.MultiAlias"]),
)
