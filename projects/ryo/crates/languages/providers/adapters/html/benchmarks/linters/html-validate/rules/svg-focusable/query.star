load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    e = select.ast("element")
    return e.no(field("attribute", "attribute", static_name = "focusable")).has(e.qualified_name.is_("svg:svg"))

QUERY = query(
    arm0(),
    suppress = suppress(["svg-focusable"]),
)
