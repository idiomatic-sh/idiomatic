load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    id = field("left", "identifier")
    return select.ast("binary-operator", op = "=").has(id, parent("do-block")).has(id.static_name.matches(not_(r"^_")), id.binding_access.is_("declaration"), id.binding_kind.is_("variable"), id.binding_id.is_(not_(id.start))).emit(id)

QUERY = query(
    arm0(),
    suppress = suppress(["Credo.Check.Refactor.VariableRebinding"]),
)
