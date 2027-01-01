load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    cond_expr = child("binary-operator", op = "=")
    return select.ast("call").has(field("target", "identifier", static_name = ["if", "unless"]), child("arguments").has(cond_expr.no(prior(), field("left", "identifier")))).emit(cond_expr)

QUERY = query(
    [
        arm0(),
        select.ast("binary-operator", op = "=").has(ancestor(["binary-operator", "block"]).has(parent("arguments").has(parent("call").has(field("target", "identifier", static_name = ["if", "unless"])))).no(prior())),
    ],
    suppress = suppress(["Credo.Check.Refactor.MatchInCondition"]),
)
