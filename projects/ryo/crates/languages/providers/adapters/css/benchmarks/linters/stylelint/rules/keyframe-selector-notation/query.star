load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    kw = select.ast("ident-token")
    a = parent("at-rule")
    return kw.has(parent("prelude").has(parent("qualified-rule").has(parent("block").has(a, child("qualified-rule").has(field("prelude", "prelude").has(child("percentage-token"))))))).has(a.static_name.matches(r"(?i)^(?:-[a-z]+-)?keyframes$"), kw.static_name.matches(r"(?i)^(?:from|to)$"))

QUERY = query(
    arm0(),
    suppress = suppress(["keyframe-selector-notation"]),
)
