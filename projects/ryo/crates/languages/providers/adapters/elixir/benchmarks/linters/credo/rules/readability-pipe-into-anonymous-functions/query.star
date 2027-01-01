load("elixir/credo/credo-directives.star", "suppress")

QUERY = query(
    select.ast("binary-operator", op = "|>").has(field("right", "call").has(field("target", "dot").has(field("left", "block").has(child("anonymous-function"))))),
    suppress = suppress(["Credo.Check.Readability.PipeIntoAnonymousFunctions"]),
)
