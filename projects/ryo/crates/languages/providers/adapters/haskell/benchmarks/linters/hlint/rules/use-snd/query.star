load("haskell/hlint/hlint-directives.star", "suppress")

def arm0():
    p2 = field("element", "variable", binding_reads = 1)
    a2 = field("expression", "variable")
    return select.ast("lambda").has(field("patterns", "patterns").has(child("tuple").has(field("element", "wildcard").first(), p2.last()).count(field("element"), 2)).count(child(), 1), a2).has(a2.binding_id.is_(p2.binding_id))

QUERY = query(
    arm0(),
    suppress = suppress(["Use snd"]),
)
