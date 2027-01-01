load("go/revive/revive-directives.star", "suppress")

def arm0():
    b = child()
    return select.ast("range-clause").has(field("left", "expression-list").has(b.last()).count(child(), 2)).has(b.text.is_("_"))

QUERY = query(
    arm0(),
    suppress = suppress(["range"]),
)
