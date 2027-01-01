load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    c = select.ast("call")
    a1 = child("alias")
    p = prior("call")
    a2 = child("alias")
    return c.has(
        field("target", "identifier", static_name = "alias"),
        child("arguments").has(a1.first()).first(),
        p.has(field("target", "identifier", static_name = "alias"), child("arguments").has(a2.first()).first()),
    ).has(lower(a1.static_name).is_(lt(lower(a2.static_name))), between(p, c).matches(not_(r"\n[ \t]*\n"))).emit(p)

QUERY = query(
    arm0(),
    suppress = suppress(["Credo.Check.Readability.AliasOrder"]),
)
