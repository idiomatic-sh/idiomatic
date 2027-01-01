load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    c = select.ast("call")
    return c.no(child("arguments").count(child(), gt(2))).has(c.static_name.is_("inspect"), c.qualified_name.is_("IO.inspect"))

QUERY = query(
    arm0(),
    suppress = suppress(["Credo.Check.Warning.IoInspect"]),
)
