load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    tr = child("call")
    return select.ast("call").has(field("target", "identifier", static_name = ["def", "defp", "defmacro", "defmacrop"]), child("do-block").has(tr.has(field("target", "identifier", static_name = "try"), child("do-block"))).count(child(), 1)).emit(tr)

QUERY = query(
    arm0(),
    suppress = suppress(["Credo.Check.Readability.PreferImplicitTry"]),
)
