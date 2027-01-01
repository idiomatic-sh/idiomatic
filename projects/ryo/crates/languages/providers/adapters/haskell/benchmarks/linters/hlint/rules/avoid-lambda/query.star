load("haskell/hlint/hlint-directives.star", "suppress")

def arm0():
    p = child("variable", binding_reads = 1)
    a = field("argument", "variable")
    return select.ast("lambda").has(field("patterns", "patterns").has(p).count(child(), 1), field("expression", "apply").has(a)).has(a.binding_id.is_(p.binding_id))

def arm1():
    p = child("variable", binding_reads = 1)
    a = field("argument", "variable")
    return select.ast("lambda").has(field("patterns", "patterns").has(p).count(child(), 1), field("expression", "infix", op = "$").has(field("right-operand", "apply").has(a))).has(a.binding_id.is_(p.binding_id))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["Avoid lambda"]),
)
