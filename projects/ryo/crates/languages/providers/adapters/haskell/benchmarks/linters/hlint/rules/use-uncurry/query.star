load("haskell/hlint/hlint-directives.star", "suppress")

def arm0():
    p1 = field("element", "variable", binding_reads = 1)
    p2 = field("element", "variable", binding_reads = 1)
    a1 = field("argument", "variable")
    a2 = field("argument", "variable")
    return select.ast("lambda").has(field("patterns", "patterns").has(child("tuple").has(p1.first(), p2.last()).count(field("element"), 2)).count(child(), 1), field("expression", "apply").has(field("function", "apply").has(a1), a2)).has(a1.binding_id.is_(p1.binding_id), a2.binding_id.is_(p2.binding_id))

QUERY = query(
    arm0(),
    suppress = suppress(["Use uncurry"]),
)
