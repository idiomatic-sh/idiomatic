load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    a = parent("at-rule")
    p = field("prelude", "prelude")
    pp = field("prelude", "prelude")
    return select.ast("qualified-rule").has(parent("block").has(a), p, after("qualified-rule").has(pp)).has(a.static_name.matches(r"(?i)^(?:-[a-z]+-)?keyframes$"), p.expression_key.is_(pp.expression_key)).emit(p)

QUERY = query(
    arm0(),
    suppress = suppress(["keyframe-block-no-duplicate-selectors"]),
)
