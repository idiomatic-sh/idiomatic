load("elixir/credo/credo-directives.star", "suppress")

QUERY = query(
    select.line(outside = ["string", "sigil"], matches = r"[ \t]+$"),
    suppress = suppress(["Credo.Check.Readability.TrailingWhiteSpace"]),
)
