load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    c = select.glob("**", path_matches = not_(r"(?:\.exs$|(?:^|/)test/|(?:^|/)config/)")).ast("call")
    return c.has(ancestor("call").has(field("target", "identifier", static_name = ["def", "defp", "defmacro", "defmacrop"]))).has(c.static_name.is_("env"), c.qualified_name.is_("Mix.env"))

QUERY = query(
    arm0(),
    suppress = suppress(["Credo.Check.Warning.MixEnv"]),
)
