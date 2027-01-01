load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    e = select.ast("element")
    return e.no(field("attribute", "attribute", static_name = "alt"), field("attribute", "attribute", static_name = "aria-hidden", string_decoded = "true"), field("attribute", "attribute", static_name = "role", string_decoded = ["presentation", "none"]), ancestor("element").has(field("attribute", "attribute", static_name = "aria-hidden", string_decoded = "true"))).has(e.qualified_name.is_("html:img"))

QUERY = query(
    arm0(),
    suppress = suppress(["wcag/h37"]),
)
