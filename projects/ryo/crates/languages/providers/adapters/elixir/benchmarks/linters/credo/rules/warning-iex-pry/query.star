load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    c = select.ast("call")
    return c.has(c.static_name.is_("pry"), c.qualified_name.is_("IEx.pry"))

QUERY = query(
    arm0(),
    suppress = suppress(["Credo.Check.Warning.IExPry"]),
)
