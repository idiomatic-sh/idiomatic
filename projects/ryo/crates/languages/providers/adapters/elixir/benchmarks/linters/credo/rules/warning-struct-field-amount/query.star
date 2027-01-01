load("elixir/credo/credo-directives.star", "suppress")

QUERY = query(
    [
        select.ast("call").has(field("target", "identifier", static_name = "defstruct"), child("arguments").has(child("list").count(child(), gt(31)))),
        select.ast("call").has(field("target", "identifier", static_name = "defstruct"), child("arguments").has(child("list").has(child("keywords").count(child("pair"), gt(31))))),
        select.ast("call").has(field("target", "identifier", static_name = "defstruct"), child("arguments").has(child("keywords").count(child("pair"), gt(31)))),
    ],
    suppress = suppress(["Credo.Check.Warning.StructFieldAmount"]),
)
