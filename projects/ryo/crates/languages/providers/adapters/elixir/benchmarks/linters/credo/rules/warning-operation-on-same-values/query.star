load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    l = field("left")
    r = field("right")
    return select.ast("binary-operator", op = ["==", ">=", "<=", "!=", ">", "<", "/", "-"]).has(l, r).has(l.expression_key.is_(r.expression_key))

QUERY = query(
    arm0(),
    suppress = suppress(["Credo.Check.Warning.OperationOnSameValues"]),
)
