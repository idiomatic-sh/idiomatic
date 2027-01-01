load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    single = child("alias")
    return select.ast("call").has(field("target", "identifier", static_name = "alias"), child("arguments").has(child("dot").has(field("right", "tuple").has(single).count(child(), 1)))).emit(single)

QUERY = query(
    arm0(),
    suppress = suppress(["Credo.Check.Readability.UnnecessaryAliasExpansion"]),
)
