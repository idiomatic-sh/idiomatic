load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    tag = select.ast("ident-token")
    return tag.has(parent("prelude").has(parent("qualified-rule"))).no(prev("delim-token", text = [".", "|"]), prev("colon-token")).has(tag.static_name.matches(r"[A-Z]"), tag.static_name.is_(not_(["altGlyph", "altGlyphDef", "altGlyphItem", "animateColor", "animateMotion", "animateTransform", "clipPath", "feBlend", "feColorMatrix", "feComponentTransfer", "feComposite", "feConvolveMatrix", "feDiffuseLighting", "feDisplacementMap", "feDistantLight", "feDropShadow", "feFlood", "feFuncA", "feFuncB", "feFuncG", "feFuncR", "feGaussianBlur", "feImage", "feMerge", "feMergeNode", "feMorphology", "feOffset", "fePointLight", "feSpecularLighting", "feSpotLight", "feTile", "feTurbulence", "foreignObject", "glyphRef", "hatchPath", "linearGradient", "radialGradient", "textPath"])))

QUERY = query(
    arm0(),
    suppress = suppress(["selector-type-case"]),
)
