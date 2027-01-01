load("elixir/credo/credo-directives.star", "suppress")

QUERY = query(
    select.contents(matches = not_(r"\n$"), text = not_(""), capture = r"([^\n]+)$"),
    suppress = suppress(["Credo.Check.Readability.TrailingBlankLine"]),
)
