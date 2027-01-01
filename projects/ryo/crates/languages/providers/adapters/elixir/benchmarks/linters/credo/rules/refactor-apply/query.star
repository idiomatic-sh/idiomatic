load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    c = select.ast("call")
    return c.has(child("arguments").has(child("list").no(before())).count(child(), 2)).no(ancestor("unary-operator", op = "@", static_name = "spec")).has(c.static_name.is_("apply"), c.qualified_name.is_("Kernel.apply"))

def arm1():
    c = select.ast("call")
    return c.has(child("arguments").has(child("list").no(before())).no(child("identifier", static_name = "__MODULE__").no(prior())).count(child(), 3)).no(ancestor("unary-operator", op = "@", static_name = "spec")).has(c.static_name.is_("apply"), c.qualified_name.is_("Kernel.apply"))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["Credo.Check.Refactor.Apply"]),
)
