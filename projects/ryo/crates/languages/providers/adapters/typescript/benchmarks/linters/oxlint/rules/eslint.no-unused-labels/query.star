load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = field("label", "identifier")
    return select.ast("labeled-statement").has(n).emit(n)

def unless_used():
    n = field("label", "identifier")
    b = field("label", "identifier")
    return select.ast("labeled-statement").has(
        n,
        contains(["break-statement", "continue-statement"]).has(b),
    ).has(b.text.is_(n.text)).emit(n)

QUERY = query(
    arm0(),
    unless = unless_used(),
    suppress = suppress(["no-unused-labels"]),
)
