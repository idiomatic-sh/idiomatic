load("haskell/hlint/hlint-directives.star", "suppress")

def arm0():
    p1 = field("element", "variable", binding_reads = 1)
    a1 = field("expression", "variable")
    return select.ast("lambda").has(field("patterns", "patterns").has(child("tuple").has(p1.first(), field("element", "wildcard").last()).count(field("element"), 2)).count(child(), 1), a1).has(a1.binding_id.is_(p1.binding_id))

QUERY = query(
    arm0(),
    suppress = suppress(["Use fst"]),
)
