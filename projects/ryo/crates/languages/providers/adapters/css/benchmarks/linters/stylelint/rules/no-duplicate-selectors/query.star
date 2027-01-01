load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    p = field("prelude", "prelude")
    pp = field("prelude", "prelude")
    return select.ast("qualified-rule").has(p, after("qualified-rule").has(pp)).has(p.expression_key.is_(pp.expression_key)).emit(p)

QUERY = query(
    arm0(),
    suppress = suppress(["no-duplicate-selectors"]),
)
