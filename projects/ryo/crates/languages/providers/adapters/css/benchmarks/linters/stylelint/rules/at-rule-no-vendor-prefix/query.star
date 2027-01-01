load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    r = select.ast("at-rule")
    return r.has(r.static_name.matches(r"(?i)^-(?:webkit|moz|ms|o)-(?:keyframes|viewport|document|supports|media|namespace|page|font-face)$"))

QUERY = query(
    arm0(),
    suppress = suppress(["at-rule-no-vendor-prefix"]),
)
