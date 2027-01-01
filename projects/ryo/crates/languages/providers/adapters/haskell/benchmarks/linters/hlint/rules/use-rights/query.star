load("haskell/hlint/hlint-directives.star", "suppress")

def arm0():
    e = field("expression", "variable")
    p = field("argument", "variable")
    return select.ast("list-comprehension").has(e, field("qualifiers", "qualifiers").has(field("qualifier", "generator").has(field("pattern", "apply").has(field("function", "constructor", static_name = "Right"), p))).count(field("qualifier"), 1)).has(e.binding_id.is_(p.binding_id))

QUERY = query(
    arm0(),
    suppress = suppress(["Use rights"]),
)
