load("css/stylelint/stylelint-directives.star", "suppress")

DEPRECATED_VALUE_KEYWORDS = [
    "activeborder",
    "activecaption",
    "appworkspace",
    "background",
    "blink",
    "break-word",
    "button",
    "buttonhighlight",
    "buttonshadow",
    "captiontext",
    "checkbox",
    "distribute",
    "element",
    "flip",
    "inactiveborder",
    "inactivecaption",
    "inactivecaptiontext",
    "infobackground",
    "infotext",
    "intrinsic",
    "listbox",
    "menu",
    "menulist",
    "menutext",
    "meter",
    "min-intrinsic",
    "optimizequality",
    "optimizespeed",
    "overlay",
    "padding-box",
    "progress-bar",
    "push-button",
    "radio",
    "reset",
    "scrollbar",
    "searchfield",
    "sideways-right",
    "slider-horizontal",
    "square-button",
    "textarea",
    "threeddarkshadow",
    "threedface",
    "threedhighlight",
    "threedlightshadow",
    "threedshadow",
    "window",
    "windowframe",
    "windowtext",
]

def arm0(branch):
    d = select.ast("declaration")
    id = field("value", "ident-token")
    base = d.has(id).has(d.static_name.matches(r"(?i)^(?:appearance|image-rendering|overflow(?:-x|-y)?|text-justify|text-orientation|user-select|zoom|text-decoration(?:-line)?|box-sizing|image-orientation|(?:min-|max-)?(?:height|width)|word-break|accent-color|background-color|border-(?:block|block-end|block-start|bottom|inline|inline-end|inline-start|left|right|top)?-?color|caret-color|color|column-rule-color|flood-color|lighting-color|outline-color|scrollbar-color|stop-color|text-decoration-color|text-emphasis-color)$"), lower(id.static_name).is_(DEPRECATED_VALUE_KEYWORDS))
    if branch == 0:
        return base.has(d.static_name.matches(r"(?i)^appearance$"), id.static_name.matches(r"(?i)^(?:button|checkbox|listbox|menulist|meter|progress-bar|push-button|radio|searchfield|slider-horizontal|square-button|textarea)$")).emit(id)
    elif branch == 1:
        return base.has(d.static_name.matches(r"(?i)^image-rendering$"), id.static_name.matches(r"(?i)^(?:optimizequality|optimizespeed)$")).emit(id)
    elif branch == 2:
        return base.has(d.static_name.matches(r"(?i)^overflow(?:-x|-y)?$"), id.static_name.matches(r"(?i)^overlay$")).emit(id)
    elif branch == 3:
        return base.has(d.static_name.matches(r"(?i)^text-justify$"), id.static_name.matches(r"(?i)^distribute$")).emit(id)
    elif branch == 4:
        return base.has(d.static_name.matches(r"(?i)^text-orientation$"), id.static_name.matches(r"(?i)^sideways-right$")).emit(id)
    elif branch == 5:
        return base.has(d.static_name.matches(r"(?i)^user-select$"), id.static_name.matches(r"(?i)^element$")).emit(id)
    elif branch == 6:
        return base.has(d.static_name.matches(r"(?i)^zoom$"), id.static_name.matches(r"(?i)^reset$")).emit(id)
    elif branch == 7:
        return base.has(d.static_name.matches(r"(?i)^text-decoration(?:-line)?$"), id.static_name.matches(r"(?i)^blink$")).emit(id)
    elif branch == 8:
        return base.has(d.static_name.matches(r"(?i)^box-sizing$"), id.static_name.matches(r"(?i)^padding-box$")).emit(id)
    elif branch == 9:
        return base.has(d.static_name.matches(r"(?i)^image-orientation$"), id.static_name.matches(r"(?i)^flip$")).emit(id)
    elif branch == 10:
        return base.has(d.static_name.matches(r"(?i)^(?:min-|max-)?(?:height|width)$"), id.static_name.matches(r"(?i)^(?:min-)?intrinsic$")).emit(id)
    elif branch == 11:
        return base.has(d.static_name.matches(r"(?i)^word-break$"), id.static_name.matches(r"(?i)^break-word$")).emit(id)
    else:
        return base.has(d.static_name.matches(r"(?i)^(?:accent-color|background-color|border-(?:block|block-end|block-start|bottom|inline|inline-end|inline-start|left|right|top)?-?color|caret-color|color|column-rule-color|flood-color|lighting-color|outline-color|scrollbar-color|stop-color|text-decoration-color|text-emphasis-color)$"), id.static_name.matches(r"(?i)^(?:activeborder|activecaption|appworkspace|background|buttonhighlight|buttonshadow|captiontext|inactiveborder|inactivecaption|inactivecaptiontext|infobackground|infotext|menu|menutext|scrollbar|threeddarkshadow|threedface|threedhighlight|threedlightshadow|threedshadow|window|windowframe|windowtext)$")).emit(id)

def arm1():
    id = select.ast("ident-token")
    f = parent("function")
    d = ancestor("declaration")
    return id.has(f.has(d)).has(f.static_name.matches(r"(?i)^(?:color|color-contrast|color-mix|contrast-color|device-cmyk|hsl|hsla|hwb|lab|lch|light-dark|oklab|oklch|rgb|rgba)$"), d.static_name.matches(r"(?i)^(?:accent-color|background-color|border-(?:block|block-end|block-start|bottom|inline|inline-end|inline-start|left|right|top)?-?color|caret-color|color|column-rule-color|flood-color|lighting-color|outline-color|scrollbar-color|stop-color|text-decoration-color|text-emphasis-color)$"), id.static_name.matches(r"(?i)^(?:activeborder|activecaption|appworkspace|background|buttonhighlight|buttonshadow|captiontext|inactiveborder|inactivecaption|inactivecaptiontext|infobackground|infotext|menu|menutext|scrollbar|threeddarkshadow|threedface|threedhighlight|threedlightshadow|threedshadow|window|windowframe|windowtext)$"))

QUERY = query(
    [arm0(branch) for branch in range(13)] + [arm1()],
    suppress = suppress(["declaration-property-value-keyword-no-deprecated"]),
)
