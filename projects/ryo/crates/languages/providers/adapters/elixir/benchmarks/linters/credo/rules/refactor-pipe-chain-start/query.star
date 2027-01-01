load("elixir/credo/credo-directives.star", "suppress")

def arm0():
    c = field("left", "call", static_name = not_(["from", "quote", "sigil_r", "sigil_w", "sigil_s"]))
    return select.ast("binary-operator", op = "|>").has(c.has(child("arguments").has(child()))).emit(c)

QUERY = query(
    arm0(),
    suppress = suppress(["Credo.Check.Refactor.PipeChainStart"]),
)
