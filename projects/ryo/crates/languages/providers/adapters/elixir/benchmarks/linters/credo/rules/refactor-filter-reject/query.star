load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    c2 = select.ast("call")
    return c2.has(child("arguments").has(child("call", static_name = "filter", qualified_name = "Enum.filter").no(prior()))).has(c2.static_name.is_("reject"), c2.qualified_name.is_("Enum.reject"))

QUERY = query(
    [
        select.ast("binary-operator", op = "|>").has(field("left", "call", static_name = "filter", qualified_name = "Enum.filter"), field("right", "call", static_name = "reject", qualified_name = "Enum.reject")),
        select.ast("binary-operator", op = "|>").has(field("left", "binary-operator", op = "|>").has(field("right", "call", static_name = "filter", qualified_name = "Enum.filter")), field("right", "call", static_name = "reject", qualified_name = "Enum.reject")),
        arm0(),
    ],
    suppress = suppress(["Credo.Check.Refactor.FilterReject"]),
)
