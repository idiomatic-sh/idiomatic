load("elixir/credo/credo-directives.star", "suppress")

QUERY = query(
    select.ast("comment", matches = r"(?i)#\s*FIXME\b"),
    suppress = suppress(["Credo.Check.Design.TagFIXME"]),
)
