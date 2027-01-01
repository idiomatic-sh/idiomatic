load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = field("property", "identifier", text = ["caller", "callee"])
    return select.ast("member-expression").has(field("object", "identifier", text = "arguments"), n).emit(n)

QUERY = query(
    arm0(),
    suppress = suppress(["no-caller"]),
)
