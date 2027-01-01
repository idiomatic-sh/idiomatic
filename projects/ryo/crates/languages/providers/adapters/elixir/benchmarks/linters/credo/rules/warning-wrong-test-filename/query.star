load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    u = child("call")
    a = child("alias")
    return select.glob("**", path_matches = [r"(?:^|/)test/.*\.exs$", not_(r"_test\.exs$")]).ast("call").has(field("target", "identifier", static_name = "defmodule"), child("do-block").has(u.has(field("target", "identifier", static_name = "use"), child("arguments").has(a.has(a.static_name.matches(r"(?:^|\.)Case$")).no(prior()))))).emit(u)

QUERY = query(
    arm0(),
    suppress = suppress(["Credo.Check.Warning.WrongTestFilename"]),
)
