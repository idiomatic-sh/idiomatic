load("css/stylelint/border-longhands.star", "BORDER_LONGHANDS")
load("css/stylelint/font-longhands.star", "FONT_LONGHANDS")
load("css/stylelint/stylelint-directives.star", "suppress")

INSET_SUB = [
    "bottom",
    "inset-block",
    "inset-block-end",
    "inset-block-start",
    "inset-inline",
    "inset-inline-end",
    "inset-inline-start",
    "left",
    "right",
    "top",
]

def exact_list(names):
    return "(?i)^(?:" + "|".join(names) + ")$"

SHORTHAND_OVERRIDES = [
    ("border", exact_list(BORDER_LONGHANDS)),
    ("font", exact_list(FONT_LONGHANDS)),
    ("inset", exact_list(INSET_SUB)),
    ("margin", r"(?i)^margin-"),
    ("padding", r"(?i)^padding-"),
    ("scroll-margin", r"(?i)^scroll-margin-"),
    ("scroll-padding", r"(?i)^scroll-padding-"),
    ("background", exact_list(["background-attachment", "background-clip", "background-color", "background-image", "background-origin", "background-position", "background-repeat", "background-size"])),
    ("animation", exact_list(["animation-delay", "animation-direction", "animation-duration", "animation-fill-mode", "animation-iteration-count", "animation-name", "animation-play-state", "animation-timing-function"])),
    ("transition", exact_list(["transition-delay", "transition-duration", "transition-property", "transition-timing-function"])),
    ("mask", exact_list(["mask-clip", "mask-composite", "mask-image", "mask-mode", "mask-origin", "mask-position", "mask-repeat", "mask-size"])),
    ("outline", exact_list(["outline-color", "outline-style", "outline-width"])),
    ("flex", exact_list(["flex-basis", "flex-grow", "flex-shrink"])),
    ("flex-flow", exact_list(["flex-direction", "flex-wrap"])),
    ("list-style", exact_list(["list-style-image", "list-style-position", "list-style-type"])),
    ("gap", exact_list(["column-gap", "row-gap"])),
    ("grid-gap", exact_list(["grid-column-gap", "grid-row-gap"])),
    ("grid-column", exact_list(["grid-column-start", "grid-column-end"])),
    ("grid-row", exact_list(["grid-row-start", "grid-row-end"])),
    ("grid-area", exact_list(["grid-column-start", "grid-column-end", "grid-row-start", "grid-row-end"])),
    ("grid-template", exact_list(["grid-template-areas", "grid-template-columns", "grid-template-rows"])),
    ("grid", exact_list(["grid-auto-columns", "grid-auto-flow", "grid-auto-rows", "grid-column-gap", "grid-row-gap", "grid-template-areas", "grid-template-columns", "grid-template-rows"])),
    ("overflow", exact_list(["overflow-block", "overflow-inline", "overflow-x", "overflow-y"])),
    ("overscroll-behavior", exact_list(["overscroll-behavior-block", "overscroll-behavior-inline", "overscroll-behavior-x", "overscroll-behavior-y"])),
    ("place-content", exact_list(["align-content", "justify-content"])),
    ("place-items", exact_list(["align-items", "justify-items"])),
    ("place-self", exact_list(["align-self", "justify-self"])),
    ("columns", exact_list(["column-count", "column-width"])),
    ("column-rule", exact_list(["column-rule-color", "column-rule-style", "column-rule-width"])),
    ("text-decoration", exact_list(["text-decoration-color", "text-decoration-line", "text-decoration-style", "text-decoration-thickness"])),
    ("text-emphasis", exact_list(["text-emphasis-color", "text-emphasis-style"])),
    ("border-radius", r"(?i)^border-.*-radius$"),
    ("border-color", r"(?i)^border-.*-color$"),
    ("border-style", r"(?i)^border-.*-style$"),
    ("border-width", r"(?i)^border-.*-width$"),
    ("border-image", r"(?i)^border-image-"),
    ("border-top", r"(?i)^border-top-"),
    ("border-right", r"(?i)^border-right-"),
    ("border-bottom", r"(?i)^border-bottom-"),
    ("border-left", r"(?i)^border-left-"),
    ("border-block", exact_list(["border-block-color", "border-block-style", "border-block-width"])),
    ("border-inline", exact_list(["border-inline-color", "border-inline-style", "border-inline-width"])),
    ("contain-intrinsic-size", r"(?i)^contain-intrinsic-"),
    ("font-synthesis", r"(?i)^font-synthesis-"),
    ("font-variant", r"(?i)^font-variant-"),
    ("margin-block", r"(?i)^margin-block-"),
    ("margin-inline", r"(?i)^margin-inline-"),
    ("padding-block", r"(?i)^padding-block-"),
    ("padding-inline", r"(?i)^padding-inline-"),
    ("inset-block", r"(?i)^inset-block-"),
    ("inset-inline", r"(?i)^inset-inline-"),
    ("scroll-margin-block", r"(?i)^scroll-margin-block-"),
    ("scroll-margin-inline", r"(?i)^scroll-margin-inline-"),
    ("scroll-padding-block", r"(?i)^scroll-padding-block-"),
    ("scroll-padding-inline", r"(?i)^scroll-padding-inline-"),
]

def make_arm(shorthand, longhand_pat):
    d = select.ast("declaration")
    n = field("name", "ident-token")
    v_prev = after("declaration")
    return d.has(
        d.static_name.matches("(?i)^" + shorthand + "$"),
        n,
        v_prev.has(v_prev.static_name.matches(longhand_pat)).first(),
    ).emit(n)

QUERY = query(
    [make_arm(sh, pat) for (sh, pat) in SHORTHAND_OVERRIDES],
    suppress = suppress(["declaration-block-no-shorthand-property-overrides"]),
)
