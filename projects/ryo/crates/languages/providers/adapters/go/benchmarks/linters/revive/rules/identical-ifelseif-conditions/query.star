load("go/revive/revive-directives.star", "suppress")

def arm0():
    c1 = field("condition")
    dup = field("alternative", "if-statement", through = ("if-statement", "alternative"))
    c2 = field("condition")
    return select.ast("if-statement").has(c1, dup.has(c2)).has(c1.expression_key.is_(c2.expression_key)).emit(dup)

QUERY = query(
    arm0(),
    suppress = suppress(["identical-ifelseif-conditions"]),
)
