load("haskell/hlint/hlint-directives.star", "suppress")

def arm0():
    p1 = child("variable", binding_reads = 1)
    p2 = child("variable", binding_reads = 1)
    a1 = field("element", "variable")
    a2 = field("element", "variable")
    return select.ast("lambda").has(field("patterns", "patterns").has(p1.first(), p2.last()).count(child(), 2), field("expression", "apply").has(field("argument", "tuple").has(a1.first(), a2.last()).count(field("element"), 2))).has(a1.binding_id.is_(p1.binding_id), a2.binding_id.is_(p2.binding_id))

QUERY = query(
    arm0(),
    suppress = suppress(["Use curry"]),
)
