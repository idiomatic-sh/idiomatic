load("go/revive/revive-directives.star", "suppress")

def arm0():
    lit = child("int-literal")
    return select.ast("assignment-statement", tag = ["add-assign", "sub-assign"]).has(field("left", "expression-list").count(child(), 1), field("right", "expression-list").has(lit).count(child(), 1)).has(lit.numeric_value.is_(1))

QUERY = query(
    arm0(),
    suppress = suppress(["increment-decrement"]),
)
