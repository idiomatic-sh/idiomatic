load("elixir/credo/credo-directives.star", "suppress")

QUERY = query(
    [
        select.ast("call").has(field("target", "identifier", static_name = "cond"), child("do-block").has(child("stab-clause").has(field("left", "arguments").has(child("boolean", static_name = "true")))).count(child("stab-clause"), 2)),
        select.ast("call").has(field("target", "identifier", static_name = "cond"), child("do-block").has(child("stab-clause").has(field("left", "arguments").has(child("boolean", static_name = "true")))).count(child("stab-clause"), 1)),
    ],
    suppress = suppress(["Credo.Check.Refactor.CondStatements"]),
)
