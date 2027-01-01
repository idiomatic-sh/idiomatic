load("go/revive/revive-directives.star", "suppress")

def arm0():
    b1 = field("consequence", "block")
    b2 = field("consequence", "block")
    return select.ast("if-statement").has(b1, field("alternative", "if-statement", through = ("if-statement", "alternative")).has(b2)).has(b1.expression_key.is_(b2.expression_key)).emit(b1)

def arm1():
    b1 = field("consequence", "block")
    b2 = field("alternative", "block", through = ("if-statement", "alternative"))
    return select.ast("if-statement").has(b1, field("alternative", "if-statement").has(b2)).has(b1.expression_key.is_(b2.expression_key)).emit(b1)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["identical-ifelseif-branches"]),
)
