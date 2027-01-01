load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    pat = field("left")
    ret = child()
    return select.ast("call").has(field("target", "identifier", static_name = "with"), child("arguments").has(child("binary-operator", op = "<-").has(pat.no(contains("map"))).no(before())), child("do-block").has(ret).no(child("else-block")).count(child(), 1)).has(pat.expression_key.is_(ret.expression_key))

QUERY = query(
    arm0(),
    suppress = suppress(["Credo.Check.Refactor.RedundantWithClauseResult"]),
)
