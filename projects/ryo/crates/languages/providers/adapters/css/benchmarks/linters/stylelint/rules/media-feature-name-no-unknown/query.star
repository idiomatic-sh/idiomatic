load("css/stylelint/stylelint-directives.star", "suppress")

KNOWN_FEATURES = r"(?i)^(?:any-hover|any-pointer|aspect-ratio|color|color-gamut|color-index|device-aspect-ratio|device-height|device-width|display-mode|dynamic-range|environment-blending|forced-colors|grid|height|horizontal-viewport-segments|hover|inverted-colors|light-level|max-aspect-ratio|max-color|max-color-index|max-device-aspect-ratio|max-device-height|max-device-width|max-height|max-horizontal-viewport-segments|max-monochrome|max-resolution|max-vertical-viewport-segments|max-width|min-aspect-ratio|min-color|min-color-index|min-device-aspect-ratio|min-device-height|min-device-width|min-height|min-horizontal-viewport-segments|min-monochrome|min-resolution|min-vertical-viewport-segments|min-width|monochrome|nav-controls|orientation|overflow-block|overflow-inline|pointer|prefers-color-scheme|prefers-contrast|prefers-reduced-data|prefers-reduced-motion|prefers-reduced-transparency|resolution|scan|scripting|update|vertical-viewport-segments|video-color-gamut|video-dynamic-range|width)$"
KNOWN_OR_KW = r"(?i)^(?:and|or|not|only|all|print|screen|any-hover|any-pointer|aspect-ratio|color|color-gamut|color-index|device-aspect-ratio|device-height|device-width|display-mode|dynamic-range|environment-blending|forced-colors|grid|height|horizontal-viewport-segments|hover|inverted-colors|light-level|max-aspect-ratio|max-color|max-color-index|max-device-aspect-ratio|max-device-height|max-device-width|max-height|max-horizontal-viewport-segments|max-monochrome|max-resolution|max-vertical-viewport-segments|max-width|min-aspect-ratio|min-color|min-color-index|min-device-aspect-ratio|min-device-height|min-device-width|min-height|min-horizontal-viewport-segments|min-monochrome|min-resolution|min-vertical-viewport-segments|min-width|monochrome|nav-controls|orientation|overflow-block|overflow-inline|pointer|prefers-color-scheme|prefers-contrast|prefers-reduced-data|prefers-reduced-motion|prefers-reduced-transparency|resolution|scan|scripting|update|vertical-viewport-segments|video-color-gamut|video-dynamic-range|width)$"

def media_rule():
    r = parent("at-rule")
    return ancestor("prelude").has(r.has(r.static_name.matches(r"(?i)^media$")))

def arm0():
    id = select.ast("ident-token")
    sb = parent("simple-block", starts_with = "(")
    return id.has(
        next("colon-token"),
        sb.has(media_rule()),
        id.static_name.starts_with(not_("-")),
        id.static_name.matches(not_(KNOWN_FEATURES)),
    )

def arm1():
    sb = select.ast("simple-block", starts_with = "(")
    id = child("ident-token")
    return sb.has(
        media_rule(),
        id.has(id.static_name.starts_with(not_("-")), id.static_name.matches(not_(KNOWN_OR_KW))),
    ).no(child("colon-token"), child("delim-token"), child("simple-block")).emit(id)

def arm2():
    sb = select.ast("simple-block", starts_with = "(")
    id = child("ident-token")
    d = child("delim-token", text = ["<", ">", "="]).last()
    return sb.has(
        media_rule(),
        id.has(id.static_name.starts_with(not_("-")), id.static_name.matches(not_(KNOWN_FEATURES))),
        d,
    ).no(child("colon-token")).has(id.start.is_(lt(d.start))).emit(id)

def arm3():
    sb = select.ast("simple-block", starts_with = "(")
    id = child("ident-token")
    d = child("delim-token", text = ["<", ">", "="]).first()
    return sb.has(
        media_rule(),
        id.has(id.static_name.starts_with(not_("-")), id.static_name.matches(not_(KNOWN_FEATURES))),
        d,
    ).no(child("colon-token")).has(id.start.is_(gt(d.start))).emit(id)

QUERY = query(
    [arm0(), arm1(), arm2(), arm3()],
    suppress = suppress(["media-feature-name-no-unknown"]),
)
