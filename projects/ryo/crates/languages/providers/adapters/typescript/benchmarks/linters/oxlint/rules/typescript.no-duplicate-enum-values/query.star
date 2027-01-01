load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    b = field("initializer", "literal")
    n = field("initializer", "literal")
    return select.ast("ts-enum-member").has(b, after("ts-enum-member").has(n).no(child("punctuator", text = "("))).has(n.expression_key.is_(b.expression_key), maximum(series_diff(series_start(b), series_start(n))).is_((b.start - n.start))).emit(n).keyed(b)

QUERY = query(
    arm0(),
    suppress = suppress(["no-duplicate-enum-values"]),
)
