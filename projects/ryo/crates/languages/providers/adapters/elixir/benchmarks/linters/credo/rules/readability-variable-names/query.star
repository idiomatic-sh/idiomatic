load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    id = select.ast("identifier")
    return id.has(id.static_name.matches(r"[A-Z]"), id.binding_access.is_("declaration"))

QUERY = query(
    arm0(),
    suppress = suppress(["Credo.Check.Readability.VariableNames"]),
)
