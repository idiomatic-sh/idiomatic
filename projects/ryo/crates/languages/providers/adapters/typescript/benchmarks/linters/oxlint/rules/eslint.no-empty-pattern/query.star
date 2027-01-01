load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    a = child("punctuator", text = "{")
    b = child("punctuator", text = "}")
    return select.ast("object-pattern").has(a.first(), b.last()).no(field("properties")).emit(a).span(a, b)

QUERY = query(
    [
        select.ast("array-pattern").no(child(), child("punctuator", text = ",")),
        arm0(),
    ],
    suppress = suppress(["no-empty-pattern"]),
)
