load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    c2 = select.ast("call")
    return c2.has(child("arguments").has(child("call", static_name = "map", qualified_name = "Enum.map").no(prior()))).has(c2.static_name.is_("join"), c2.qualified_name.is_("Enum.join"))

QUERY = query(
    [
        select.ast("binary-operator", op = "|>").has(field("left", "call", static_name = "map", qualified_name = "Enum.map"), field("right", "call", static_name = "join", qualified_name = "Enum.join")),
        select.ast("binary-operator", op = "|>").has(field("left", "binary-operator", op = "|>").has(field("right", "call", static_name = "map", qualified_name = "Enum.map")), field("right", "call", static_name = "join", qualified_name = "Enum.join")),
        arm0(),
    ],
    suppress = suppress(["Credo.Check.Refactor.MapJoin"]),
)
