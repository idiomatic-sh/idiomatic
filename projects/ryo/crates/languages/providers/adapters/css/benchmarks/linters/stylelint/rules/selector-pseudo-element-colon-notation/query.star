load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    pe = select.ast("ident-token")
    return pe.has(prev("colon-token").no(prev("colon-token")), ancestor("prelude").has(parent("qualified-rule"))).has(pe.static_name.matches(r"(?i)^(?:before|after|first-line|first-letter)$"))

QUERY = query(
    arm0(),
    suppress = suppress(["selector-pseudo-element-colon-notation"]),
)
