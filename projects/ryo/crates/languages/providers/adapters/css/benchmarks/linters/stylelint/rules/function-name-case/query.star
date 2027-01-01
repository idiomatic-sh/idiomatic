load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    f = select.ast("function")
    return f.has(f.static_name.matches(r"[A-Z]"), f.static_name.is_(not_(["translateX", "translateY", "translateZ", "translate3d", "scaleX", "scaleY", "scaleZ", "scale3d", "rotateX", "rotateY", "rotateZ", "rotate3d", "skewX", "skewY", "matrix3d", "attr", "feBlend", "feColorMatrix", "feComponentTransfer", "feComposite", "feConvolveMatrix", "feDiffuseLighting", "feDisplacementMap", "feDistantLight", "feDropShadow", "feFlood", "feFuncA", "feFuncB", "feFuncG", "feFuncR", "feGaussianBlur", "feImage", "feMerge", "feMergeNode", "feMorphology", "feOffset", "fePointLight", "feSpecularLighting", "feSpotLight", "feTile", "feTurbulence"])))

QUERY = query(
    arm0(),
    suppress = suppress(["function-name-case"]),
)
