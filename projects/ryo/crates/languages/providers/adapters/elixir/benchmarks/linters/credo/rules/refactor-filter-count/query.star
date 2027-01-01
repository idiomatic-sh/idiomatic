load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    c2 = select.ast("call")
    return c2.has(child("arguments").has(child("call", static_name = "filter", qualified_name = "Enum.filter").no(prior())).count(child(), 1)).has(c2.static_name.is_("count"), c2.qualified_name.is_("Enum.count"))

QUERY = query(
    [
        select.ast("binary-operator", op = "|>").has(field("left", "call", static_name = "filter", qualified_name = "Enum.filter"), field("right", "call", static_name = "count", qualified_name = "Enum.count").no(child("arguments").has(child()))),
        select.ast("binary-operator", op = "|>").has(field("left", "binary-operator", op = "|>").has(field("right", "call", static_name = "filter", qualified_name = "Enum.filter")), field("right", "call", static_name = "count", qualified_name = "Enum.count").no(child("arguments").has(child()))),
        arm0(),
    ],
    suppress = suppress(["Credo.Check.Refactor.FilterCount"]),
)
