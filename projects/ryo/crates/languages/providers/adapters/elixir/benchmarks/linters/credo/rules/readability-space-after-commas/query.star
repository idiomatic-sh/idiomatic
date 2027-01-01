load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    c = select.ast("comma")
    return c.has(char_len(trailing_gap(c)).is_(0))

QUERY = query(
    arm0(),
    suppress = suppress(["Credo.Check.Readability.SpaceAfterCommas"]),
)
