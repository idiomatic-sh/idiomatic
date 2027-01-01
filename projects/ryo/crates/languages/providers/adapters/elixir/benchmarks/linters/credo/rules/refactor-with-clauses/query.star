load("elixir/credo/credo-directives.star", "suppress")

QUERY = query(
    [
        select.ast("call").has(field("target", "identifier", static_name = "with"), child("arguments").has(child()).no(child("binary-operator", op = "<-").no(after())), child("do-block")),
        select.ast("call").has(field("target", "identifier", static_name = "with"), child("arguments").no(child("binary-operator", op = "<-").no(before())).count(child(), gt(1)), child("do-block")),
    ],
    suppress = suppress(["Credo.Check.Refactor.WithClauses"]),
)
