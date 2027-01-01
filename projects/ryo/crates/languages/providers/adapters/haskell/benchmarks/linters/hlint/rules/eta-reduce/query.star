load("haskell/hlint/hlint-directives.star", "suppress")

def arm0():
    p = child("variable", binding_reads = 1)
    a = field("argument", "variable")
    return select.ast("function").has(field("patterns", "patterns").has(p.last()), field("match", "match").has(field("expression", "apply").has(a)).no(field("guards"))).no(before_same("static_name", "function"), after_same("static_name", "function")).has(a.binding_id.is_(p.binding_id))

QUERY = query(
    arm0(),
    suppress = suppress(["Eta reduce"]),
)
