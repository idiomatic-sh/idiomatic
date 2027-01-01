load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    u = select.ast("unary-operator", op = "@")
    return u.has(u.static_name.matches(r"[A-Z]"))

QUERY = query(
    arm0(),
    suppress = suppress(["Credo.Check.Readability.ModuleAttributeNames"]),
)
