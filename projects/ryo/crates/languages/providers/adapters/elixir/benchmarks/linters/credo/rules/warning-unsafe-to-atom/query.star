load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    c = select.ast("call")
    return c.no(ancestor("unary-operator", op = "@"), ancestor("call", static_name = "unquote")).has(c.static_name.is_(["to_atom", "concat", "binary_to_atom", "list_to_atom"]), c.qualified_name.is_(["String.to_atom", "List.to_atom", "Module.concat", ":erlang.binary_to_atom", ":erlang.list_to_atom"]))

QUERY = query(
    arm0(),
    suppress = suppress(["Credo.Check.Warning.UnsafeToAtom"]),
)
