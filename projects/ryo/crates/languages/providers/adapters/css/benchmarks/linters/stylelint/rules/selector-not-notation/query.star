load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    f = select.ast("function")
    c = prev("colon-token")
    p = prev("function")
    return f.has(c.has(p.has(prev("colon-token"))), ancestor("prelude").has(parent("qualified-rule"))).has(f.static_name.matches(r"(?i)^not$"), p.static_name.matches(r"(?i)^not$")).emit(c).span(c, f)

QUERY = query(
    arm0(),
    suppress = suppress(["selector-not-notation"]),
)
