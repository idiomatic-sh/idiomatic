load("haskell/hlint/hlint-directives.star", "suppress")

def arm0():
    p = field("argument", "variable")
    e = field("argument", "variable")
    return select.ast("case").has(field("alternatives", "alternatives").has(field("alternative", "alternative").has(field("pattern", "constructor", static_name = "Nothing"), field("match", "match").no(field("guards"))), field("alternative", "alternative").has(field("pattern", "apply").has(field("function", "constructor", static_name = "Just"), p), field("match", "match").has(field("expression", "apply").has(e)).no(field("guards")))).count(field("alternative"), 2)).has(p.binding_id.is_(e.binding_id), p.binding_reads.is_(1))

QUERY = query(
    arm0(),
    suppress = suppress(["Replace case with maybe"]),
)
