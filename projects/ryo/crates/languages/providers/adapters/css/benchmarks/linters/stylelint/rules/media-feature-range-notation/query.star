load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    id = select.ast("ident-token")
    sb = parent("simple-block")
    r = parent("at-rule")
    return id.has(next("colon-token"), sb.has(ancestor("prelude").has(r))).has(sb.op.is_("("), r.static_name.matches(r"(?i)^media$"), id.static_name.matches(r"(?i)^(?:min|max)-(?:width|height|aspect-ratio|color|color-index|monochrome|resolution|device-width|device-height|device-aspect-ratio)$"))

QUERY = query(
    arm0(),
    suppress = suppress(["media-feature-range-notation"]),
)
