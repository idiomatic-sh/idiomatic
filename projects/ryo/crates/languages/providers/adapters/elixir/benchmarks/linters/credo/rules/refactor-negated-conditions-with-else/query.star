load("elixir/credo/credo-directives.star", "suppress")

QUERY = query(
    [
        select.ast("call").has(field("target", "identifier", static_name = "if"), child("arguments").has(child("unary-operator", op = ["!", "not"]).no(prior())), child("do-block").has(child("else-block"))),
        select.ast("call").has(field("target", "identifier", static_name = "if"), child("arguments").has(child("unary-operator", op = ["!", "not"]).no(prior()), child("keywords").has(child("pair", static_name = "else")))),
    ],
    suppress = suppress(["Credo.Check.Refactor.NegatedConditionsWithElse"]),
)
