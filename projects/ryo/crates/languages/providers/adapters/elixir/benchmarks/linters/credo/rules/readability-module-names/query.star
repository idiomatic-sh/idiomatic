load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    name = child("alias")
    return select.ast("call").has(field("target", "identifier", static_name = "defmodule"), child("arguments").has(name.has(name.static_name.matches(r"_")).no(prior()))).emit(name)

QUERY = query(
    arm0(),
    suppress = suppress(["Credo.Check.Readability.ModuleNames"]),
)
