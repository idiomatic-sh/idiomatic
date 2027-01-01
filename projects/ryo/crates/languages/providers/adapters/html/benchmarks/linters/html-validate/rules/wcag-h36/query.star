load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    e = select.ast("element")
    return e.has(field("attribute", "attribute", static_name = "type", string_decoded = "image")).no(field("attribute", "attribute", static_name = "aria-hidden", string_decoded = "true"), ancestor("element").has(field("attribute", "attribute", static_name = "aria-hidden", string_decoded = "true"))).has(e.qualified_name.is_("html:input"))

def arm1():
    e = select.ast("element")
    alt = field("attribute", "attribute", static_name = "alt")
    return e.has(alt).has(e.qualified_name.is_("html:input"), alt.string_decoded.matches(r"\S"))

QUERY = query(
    arm0(),
    unless = arm1(),
    suppress = suppress(["wcag/h36"]),
)
