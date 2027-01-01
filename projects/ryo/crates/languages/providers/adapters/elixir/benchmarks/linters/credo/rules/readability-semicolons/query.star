load("elixir/credo/credo-directives.star", "suppress")

QUERY = query(
    select.ast("semicolon"),
    suppress = suppress(["Credo.Check.Readability.Semicolons"]),
)
