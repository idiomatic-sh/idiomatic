load("haskell/hlint/hlint-directives.star", "suppress")

def arm0():
    p = child("variable", binding_reads = 1)
    a = field("element", "variable")
    return select.ast("lambda").has(ancestor("haskell").has(child("pragma", static_name = "LANGUAGE").has(child("pragma-lex", matches = r"\bTupleSections\b"))), field("patterns", "patterns").has(p.first()).count(child(), 1), field("expression", "tuple").has(a).count(field("element"), 2)).has(a.binding_id.is_(p.binding_id))

QUERY = query(
    arm0(),
    suppress = suppress(["Use tuple-section"]),
)
