load("elixir/credo/credo-directives.star", "suppress")

QUERY = query(
    select.ast("whitespace", matches = r"\r?\n[ \t]*\r?\n[ \t]*\r?\n", capture = r"\r?\n[ \t]*\r?\n([ \t]*\r?\n)"),
    suppress = suppress(["Credo.Check.Readability.RedundantBlankLines"]),
)
