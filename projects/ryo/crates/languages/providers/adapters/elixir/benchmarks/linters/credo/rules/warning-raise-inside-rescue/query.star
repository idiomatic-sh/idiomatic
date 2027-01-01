load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    c = select.ast("call")
    return c.has(ancestor("rescue-block")).has(c.static_name.is_("raise"), c.qualified_name.is_("Kernel.raise"))

QUERY = query(
    arm0(),
    suppress = suppress(["Credo.Check.Warning.RaiseInsideRescue"]),
)
