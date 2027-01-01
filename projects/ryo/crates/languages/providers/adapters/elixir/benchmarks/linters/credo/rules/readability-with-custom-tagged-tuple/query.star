load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    b = child("binary-operator", op = "<-")
    a1 = child("atom")
    a2 = child("atom")
    return select.ast("call").has(field("target", "identifier", static_name = "with"), child("arguments").has(b.has(field("left", "tuple").has(a1.no(prior()).first()).count(child(), 2), field("right", "tuple").has(a2.no(prior()).first()).count(child(), 2)))).has(a1.static_name.is_(a2.static_name)).emit(b)

QUERY = query(
    arm0(),
    suppress = suppress(["Credo.Check.Readability.WithCustomTaggedTuple"]),
)
