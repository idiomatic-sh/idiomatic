load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    p = select.ast("ident-token")
    return p.has(prev("colon-token"), ancestor("prelude").has(parent("qualified-rule"))).has(p.static_name.matches(r"(?i)^(?:-(?:webkit|moz|ms)-input-placeholder|-moz-placeholder|-ms-input-placeholder|-webkit-full-screen|-moz-full-screen|-ms-fullscreen|-webkit-any-link|-moz-any-link|-moz-selection|-webkit-autofill)$"))

QUERY = query(
    arm0(),
    suppress = suppress(["selector-no-vendor-prefix"]),
)
