load("css/stylelint/length-units.star", "LENGTH_UNITS")
load("css/stylelint/stylelint-directives.star", "suppress")

LENGTH_FEATURES = [
    "width",
    "min-width",
    "max-width",
    "height",
    "min-height",
    "max-height",
    "device-width",
    "min-device-width",
    "max-device-width",
    "device-height",
    "min-device-height",
    "max-device-height",
]
RES_FEATURES = ["resolution", "min-resolution", "max-resolution"]
INT_FEATURES = [
    "color",
    "min-color",
    "max-color",
    "color-index",
    "min-color-index",
    "max-color-index",
    "monochrome",
    "min-monochrome",
    "max-monochrome",
    "horizontal-viewport-segments",
    "vertical-viewport-segments",
]
RATIO_FEATURES = [
    "aspect-ratio",
    "min-aspect-ratio",
    "max-aspect-ratio",
    "device-aspect-ratio",
    "min-device-aspect-ratio",
    "max-device-aspect-ratio",
]

IDENT_RULES = [
    (["hover", "any-hover"], ["none", "hover"]),
    (["pointer", "any-pointer"], ["none", "coarse", "fine"]),
    (["color-gamut", "video-color-gamut"], ["srgb", "p3", "rec2020"]),
    (["dynamic-range", "video-dynamic-range"], ["standard", "high"]),
    ("display-mode", ["fullscreen", "standalone", "minimal-ui", "browser", "picture-in-picture"]),
    ("environment-blending", ["opaque", "additive", "subtractive"]),
    ("forced-colors", ["none", "active"]),
    ("inverted-colors", ["none", "inverted"]),
    ("nav-controls", ["none", "back"]),
    ("orientation", ["portrait", "landscape"]),
    ("overflow-block", ["none", "scroll", "paged"]),
    ("overflow-inline", ["none", "scroll"]),
    ("prefers-color-scheme", ["light", "dark"]),
    ("prefers-contrast", ["no-preference", "less", "more", "custom"]),
    (["prefers-reduced-data", "prefers-reduced-motion", "prefers-reduced-transparency"], ["no-preference", "reduce"]),
    ("scan", ["interlace", "progressive"]),
    ("scripting", ["none", "initial-only", "enabled"]),
    ("update", ["none", "slow", "fast"]),
    (RES_FEATURES, "infinite"),
]

IDENT_FORBIDDEN_FEATURES = LENGTH_FEATURES + INT_FEATURES + RATIO_FEATURES + ["grid"]

def media_base(val_kind):
    a = select.ast("at-rule")
    sb = contains("simple-block", starts_with = "(")
    feat = child("ident-token")
    val = child(val_kind)
    return (
        a.has(
            a.static_name.matches(r"(?i)^media$"),
            child("prelude").has(
                sb.has(
                    feat.has(next("colon-token")).last(),
                    val,
                    val.start.is_(gt(feat.start)),
                )
            ),
        ),
        feat,
        val,
    )

def ident_rule_arm(feats, allowed):
    base, feat, val = media_base("ident-token")
    return base.has(
        val.static_name.starts_with(not_("-")),
        lower(feat.static_name).is_(feats),
        lower(val.static_name).is_(not_(allowed)),
    ).emit(val)

def ident_forbidden_arm():
    base, feat, val = media_base("ident-token")
    return base.has(
        val.static_name.starts_with(not_("-")),
        lower(feat.static_name).is_(IDENT_FORBIDDEN_FEATURES),
    ).emit(val)

def dim_arm(branch):
    base, feat, val = media_base("dimension-token")
    if branch == 0:
        return base.has(lower(feat.static_name).is_(LENGTH_FEATURES), lower(val.numeric_suffix).is_(not_(LENGTH_UNITS))).emit(val)
    elif branch == 1:
        return base.has(lower(feat.static_name).is_(RES_FEATURES), lower(val.numeric_suffix).is_(not_(["dpcm", "dpi", "dppx", "x"]))).emit(val)
    return base.has(
        lower(feat.static_name).is_(not_(LENGTH_FEATURES + RES_FEATURES)),
        feat.static_name.starts_with(not_("-")),
    ).emit(val)

QUERY = query(
    [ident_rule_arm(f, a) for (f, a) in IDENT_RULES] +
    [ident_forbidden_arm()] +
    [dim_arm(b) for b in range(3)],
    suppress = suppress(["media-feature-name-value-no-unknown"]),
)
