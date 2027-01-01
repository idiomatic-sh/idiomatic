load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    e = select.ast("element")
    return e.has(e.qualified_name.is_(["html:acronym", "html:applet", "html:basefont", "html:bgsound", "html:big", "html:blink", "html:center", "html:dir", "html:font", "html:frame", "html:frameset", "html:isindex", "html:keygen", "html:listing", "html:marquee", "html:menuitem", "html:multicol", "html:nextid", "html:nobr", "html:noembed", "html:noframes", "html:param", "html:plaintext", "html:rb", "html:rtc", "html:spacer", "html:strike", "html:tt", "html:xmp"]))

QUERY = query(
    arm0(),
    suppress = suppress(["deprecated"]),
)
