load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    q = select.ast("call")
    d = child("do-block")
    return q.has(field("target", "identifier", static_name = "quote"), d).has((d.end_line - q.line).is_(gt(151)))

QUERY = query(
    arm0(),
    suppress = suppress(["Credo.Check.Refactor.LongQuoteBlocks"]),
)
