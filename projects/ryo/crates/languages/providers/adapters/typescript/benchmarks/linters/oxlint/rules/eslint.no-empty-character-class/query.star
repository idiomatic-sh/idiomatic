load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = child("regular-expression", matches = r"\[")
    return select.ast("literal", starts_with = "/").has(n).has(n.pattern_class.is_("empty")).emit(n)

QUERY = query(
    arm0(),
    suppress = suppress(["no-empty-character-class"]),
)
