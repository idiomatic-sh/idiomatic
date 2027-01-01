load("elixir/credo/credo-directives.star", "suppress")

QUERY = query(
    [
        select.ast("call").has(field("target", "identifier", static_name = "unless"), child("do-block").has(child("else-block"))).no(parent("unary-operator", op = "@")),
        select.ast("call").has(field("target", "identifier", static_name = "unless"), child("arguments").has(child("keywords").has(child("pair", static_name = "else")))).no(parent("unary-operator", op = "@")),
    ],
    suppress = suppress(["Credo.Check.Refactor.UnlessWithElse"]),
)
