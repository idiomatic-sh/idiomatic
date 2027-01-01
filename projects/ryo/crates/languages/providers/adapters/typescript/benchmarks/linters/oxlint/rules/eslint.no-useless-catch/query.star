load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = child("identifier-token")
    a = field("argument", "identifier")
    return select.ast("catch-clause").has(field("param", "identifier").has(n.first()), field("body", "block-statement").has(field("body", "throw-statement").has(a).first()).count(child(), 1).first()).has(n.text.is_(a.text)).emit(n)

QUERY = query(
    arm0(),
    suppress = suppress(["no-useless-catch"]),
)
