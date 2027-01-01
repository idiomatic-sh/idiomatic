load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    c = select.ast("call")
    return c.no(parent("unary-operator", op = "@")).has(c.static_name.is_("dbg"), c.qualified_name.is_("Kernel.dbg"))

QUERY = query(
    [
        arm0(),
        select.ast("unary-operator", op = "&").has(field("operand", "binary-operator", op = "/").has(field("left", "identifier", static_name = "dbg"))),
    ],
    suppress = suppress(["Credo.Check.Warning.Dbg"]),
)
