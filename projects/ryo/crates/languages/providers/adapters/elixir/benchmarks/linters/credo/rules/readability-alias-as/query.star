load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    p = child("pair", static_name = "as")
    return select.ast("call").has(field("target", "identifier", static_name = "alias"), child("arguments").has(child("keywords").has(p))).emit(p)

QUERY = query(
    arm0(),
    suppress = suppress(["Credo.Check.Readability.AliasAs"]),
)
