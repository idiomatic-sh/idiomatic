load("css/stylelint/stylelint-directives.star", "suppress")

RANGE_FEATURES = [
    "aspect-ratio",
    "color",
    "color-index",
    "device-aspect-ratio",
    "device-height",
    "device-width",
    "height",
    "horizontal-viewport-segments",
    "monochrome",
    "resolution",
    "vertical-viewport-segments",
    "width",
]

def media_rule():
    r = parent("at-rule")
    return ancestor("prelude").has(r.has(r.static_name.matches(r"(?i)^media$")))

def arm0():
    return select.ast("simple-block", text = "()").has(media_rule())

def arm1():
    feat = select.ast("ident-token")
    sb = parent("simple-block", starts_with = "(")
    return feat.has(sb.has(media_rule()), next("colon-token"), feat.static_name.starts_with("--")).emit(sb)

def range_arm(is_before, branch):
    feat = select.ast("ident-token")
    sb = parent("simple-block", starts_with = "(")
    delim = before("delim-token", text = ["<", ">", "="]).first() if is_before else after("delim-token", text = ["<", ">", "="]).first()
    base = feat.has(sb.has(media_rule()), delim)
    if branch == 0:
        return base.has(feat.static_name.starts_with("--")).emit(sb)
    elif branch == 1:
        return base.has(lower(feat.static_name).starts_with("min-")).emit(sb)
    elif branch == 2:
        return base.has(lower(feat.static_name).starts_with("max-")).emit(sb)
    else:
        return base.has(lower(feat.static_name).is_(not_(RANGE_FEATURES))).emit(sb)

def arm4(prefix):
    sb = select.ast("simple-block", starts_with = "(")
    feat = child("ident-token")
    return sb.has(
        media_rule(),
        feat,
    ).no(
        child("colon-token"),
        child("delim-token", text = ["<", ">", "="]),
        child("simple-block"),
    ).has(lower(feat.static_name).starts_with(prefix))

QUERY = query(
    [arm0(), arm1()]
    + [range_arm(True, b) for b in range(4)]
    + [range_arm(False, b) for b in range(4)]
    + [arm4("min-"), arm4("max-")],
    suppress = suppress(["media-query-no-invalid"]),
)
