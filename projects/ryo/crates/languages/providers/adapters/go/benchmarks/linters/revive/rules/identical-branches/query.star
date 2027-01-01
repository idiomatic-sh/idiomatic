load("go/revive/revive-directives.star", "suppress")

def arm0():
    c = field("consequence", "block")
    a = field("alternative", "block")
    return select.ast("if-statement").has(c, a).has(c.expression_key.is_(a.expression_key))

QUERY = query(
    arm0(),
    suppress = suppress(["identical-branches"]),
)
