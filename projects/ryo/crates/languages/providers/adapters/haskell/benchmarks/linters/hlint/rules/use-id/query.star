load("haskell/hlint/hlint-directives.star", "suppress")

def arm0():
    p = child("variable")
    e = field("expression", "variable")
    return select.ast("lambda").has(field("patterns", "patterns").has(p).count(child(), 1), e).has(p.binding_id.is_(e.binding_id))

QUERY = query(
    arm0(),
    suppress = suppress(["Use id"]),
)
