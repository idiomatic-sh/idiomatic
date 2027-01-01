load("css/stylelint/page-descriptors.star", "PAGE_DESCRIPTORS")
load("css/stylelint/page-margin-descriptors.star", "PAGE_MARGIN_DESCRIPTORS")
load("css/stylelint/position-try-descriptors.star", "POSITION_TRY_DESCRIPTORS")
load("css/stylelint/stylelint-directives.star", "suppress")

COUNTER_STYLE_DESCRIPTORS = [
    "additive-symbols",
    "fallback",
    "negative",
    "pad",
    "prefix",
    "range",
    "speak-as",
    "suffix",
    "symbols",
    "system",
]
FONT_FACE_DESCRIPTORS = [
    "ascent-override",
    "descent-override",
    "font-display",
    "font-family",
    "font-feature-settings",
    "font-stretch",
    "font-style",
    "font-variation-settings",
    "font-weight",
    "line-gap-override",
    "size-adjust",
    "src",
    "unicode-range",
]
PAGE_MARGIN_AT_RULES = [
    "bottom-center",
    "bottom-left",
    "bottom-left-corner",
    "bottom-right",
    "bottom-right-corner",
    "left-bottom",
    "left-middle",
    "left-top",
    "right-bottom",
    "right-middle",
    "right-top",
    "top-center",
    "top-left",
    "top-left-corner",
    "top-right",
    "top-right-corner",
]

def arm0(branch):
    n = field("name", "ident-token")
    a = parent("at-rule")
    base = select.ast("declaration").has(n, parent("block").has(a))
    if branch == 0:
        return base.has(lower(a.static_name).is_("counter-style"), lower(n.static_name).is_(not_(COUNTER_STYLE_DESCRIPTORS))).emit(n)
    elif branch == 1:
        return base.has(lower(a.static_name).is_("font-face"), lower(n.static_name).is_(not_(FONT_FACE_DESCRIPTORS))).emit(n)
    elif branch == 2:
        return base.has(lower(a.static_name).is_("font-palette-values"), lower(n.static_name).is_(not_(["base-palette", "font-family", "override-colors"]))).emit(n)
    elif branch == 3:
        return base.has(lower(a.static_name).is_("page"), lower(n.static_name).is_(not_(PAGE_DESCRIPTORS))).emit(n)
    elif branch == 4:
        return base.has(lower(a.static_name).is_("position-try"), lower(n.static_name).is_(not_(POSITION_TRY_DESCRIPTORS))).emit(n)
    elif branch == 5:
        return base.has(lower(a.static_name).is_("property"), lower(n.static_name).is_(not_(["inherits", "initial-value", "syntax"]))).emit(n)
    elif branch == 6:
        return base.has(lower(a.static_name).is_("view-transition"), lower(n.static_name).is_(not_(["navigation", "types"]))).emit(n)
    else:
        return base.has(lower(a.static_name).is_(PAGE_MARGIN_AT_RULES), lower(n.static_name).is_(not_(PAGE_MARGIN_DESCRIPTORS))).emit(n)

QUERY = query(
    [arm0(branch) for branch in range(8)],
    suppress = suppress(["at-rule-descriptor-no-unknown"]),
)
