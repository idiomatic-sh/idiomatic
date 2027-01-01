load("elixir/credo/credo-directives.star", "suppress")

QUERY = query(
    [
        select.ast("call").has(field("target", "identifier", static_name = ["def", "defp", "defmacro", "defmacrop"]), child("arguments").has(child("call").has(child("arguments").count(child(), gt(8))).no(prior()))),
        select.ast("call").has(field("target", "identifier", static_name = ["def", "defp", "defmacro", "defmacrop"]), child("arguments").has(child("binary-operator", op = "when").has(field("left", "call").has(child("arguments").count(child(), gt(8)))).no(prior()))),
    ],
    suppress = suppress(["Credo.Check.Refactor.FunctionArity"]),
)
