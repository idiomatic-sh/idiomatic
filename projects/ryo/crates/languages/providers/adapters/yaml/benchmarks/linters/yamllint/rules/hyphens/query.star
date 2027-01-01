load("yaml/yamllint/yamllint-directives.star", "suppress")

def arm0():
    d = child("dash")
    item = child(["block-node", "flow-node"])
    return select.ast("block-sequence-item").has(d.first(), item.first()).has(char_len(trailing_gap(d)).is_(gt(1)), d.end_line.is_(item.line)).emit(d)

QUERY = query(
    arm0(),
    suppress = suppress(["hyphens"]),
)
