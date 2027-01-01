load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    tag = select.ast("ident-token")
    return tag.has(parent("prelude").has(parent("qualified-rule"))).no(prev("delim-token", text = [".", "|"]), prev("colon-token")).has(tag.static_name.matches(r"(?i)^(?:acronym|applet|basefont|bgsound|big|blink|center|content|dir|font|frame|frameset|isindex|keygen|listing|marquee|menuitem|multicol|nextid|nobr|noembed|noframes|param|plaintext|popup|rb|rtc|selectmenu|shadow|spacer|strike|tt|xmp|altGlyph|altGlyphDef|altGlyphItem|animateColor|color-profile|cursor|font-face|font-face-format|font-face-name|font-face-src|font-face-uri|glyph|glyphRef|hatchPath|hkern|missing-glyph|tref|vkern)$"))

def arm1():
    pc = select.ast("ident-token")
    c = prev("colon-token")
    return pc.has(c.no(prev("colon-token")), ancestor("prelude").has(parent("qualified-rule"))).has(pc.static_name.matches(r"(?i)^(?:-moz-any|-webkit-any|contains|drop|focus-ring|fullscreen-ancestor|matches|popup-open|top-layer|user-error)$")).emit(c).span(c, pc)

def arm2():
    f = select.ast("function")
    c = prev("colon-token")
    return f.has(c.no(prev("colon-token")), ancestor("prelude").has(parent("qualified-rule"))).has(f.static_name.matches(r"(?i)^(?:-moz-any|-webkit-any|contains|drop|matches)$")).emit(c).span(c, f)

def arm3():
    pe = select.ast("ident-token")
    c1 = prev("colon-token")
    return pe.has(prev("colon-token").has(c1), ancestor("prelude").has(parent("qualified-rule"))).has(pe.static_name.matches(r"(?i)^(?:content|shadow)$")).emit(c1).span(c1, pe)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
    suppress = suppress(["selector-no-deprecated"]),
)
