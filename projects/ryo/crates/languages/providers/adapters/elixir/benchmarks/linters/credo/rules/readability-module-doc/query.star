load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    name = child("alias")
    return select.glob("**", path_matches = not_(r"\.exs$")).ast("call").has(field("target", "identifier", static_name = "defmodule"), child("arguments").has(name.has(name.static_name.matches(not_(r"(?:\.\w+Controller|\.Endpoint|\.\w+Live(?:\.\w+)?|\.Repo|\.Router|\.\w+Socket|\.Telemetry|\.\w+View|\.\w+HTML|\.\w+JSON|\.MixProject)$"))).no(prior())), child("do-block").no(child("unary-operator", op = "@", static_name = "moduledoc")))

QUERY = query(
    arm0(),
    suppress = suppress(["Credo.Check.Readability.ModuleDoc"]),
)
