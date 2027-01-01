load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    e = select.ast("element")
    href = field("attribute", "attribute", static_name = "href")
    return e.has(href).no(field("attribute", "attribute", static_name = "alt")).has(e.qualified_name.is_("html:area")).emit(href)

def arm1():
    e = select.ast("element")
    alt = field("attribute", "attribute", static_name = "alt")
    return e.has(field("attribute", "attribute", static_name = "href"), alt).has(e.qualified_name.is_("html:area"), alt.string_decoded.matches(r"^\s*$")).emit(alt)

def arm2():
    e = select.ast("element")
    alt = field("attribute", "attribute", static_name = "alt")
    return e.has(alt).no(field("attribute", "attribute", static_name = "href")).has(e.qualified_name.is_("html:area")).emit(alt)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["area-alt"]),
)
