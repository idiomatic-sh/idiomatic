load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    id = select.ast("ident-token")
    sb = parent("simple-block")
    r = parent("at-rule")
    return id.has(sb.has(ancestor("prelude").has(r))).has(sb.op.is_("("), r.static_name.matches(r"(?i)^media$"), id.static_name.matches(r"(?i)^-(?:webkit|moz|ms|o)-"))

QUERY = query(
    arm0(),
    suppress = suppress(["media-feature-name-no-vendor-prefix"]),
)
