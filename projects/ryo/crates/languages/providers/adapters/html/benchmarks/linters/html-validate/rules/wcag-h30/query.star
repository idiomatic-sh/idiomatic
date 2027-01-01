load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    e = select.ast("element")
    return e.has(field("attribute", "attribute", static_name = "href")).no(field("attribute", "attribute", static_name = "aria-hidden", string_decoded = "true"), field("attribute", "attribute", static_name = ["aria-label", "aria-labelledby"], string_decoded = not_("")), ancestor("element").has(field("attribute", "attribute", static_name = "aria-hidden", string_decoded = "true"))).has(e.qualified_name.is_("html:a"))

def arm1():
    e = select.ast("element")
    t = contains("text")
    return e.has(t).has(e.qualified_name.is_("html:a"), t.string_decoded.matches(r"\S"))

def arm2():
    e = select.ast("element")
    alt = field("attribute", "attribute", static_name = "alt")
    return e.has(contains("element", static_name = "img").has(alt)).has(e.qualified_name.is_("html:a"), alt.string_decoded.matches(r"\S"))

QUERY = query(
    arm0(),
    unless = [
        arm1(),
        arm2(),
    ],
    suppress = suppress(["wcag/h30"]),
)
