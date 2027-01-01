load("elixir/credo/credo-directives.star", "suppress")

QUERY = query(
    select.ast("call").has(field("target", "identifier", static_name = "case"), child("do-block").has(child("stab-clause").has(field("left", "arguments").has(child("boolean", static_name = "true"))), child("stab-clause").has(field("left", "arguments").has(child("boolean", static_name = "false")))).count(child("stab-clause"), 2)),
    suppress = suppress(["Credo.Check.Refactor.CaseTrivialMatches"]),
)
