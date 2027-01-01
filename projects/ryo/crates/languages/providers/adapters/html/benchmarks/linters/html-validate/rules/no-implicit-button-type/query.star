load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    e = select.ast("element")
    return e.no(field("attribute", "attribute", static_name = "type")).has(e.qualified_name.is_("html:button"))

QUERY = query(
    arm0(),
    suppress = suppress(["no-implicit-button-type"]),
)
