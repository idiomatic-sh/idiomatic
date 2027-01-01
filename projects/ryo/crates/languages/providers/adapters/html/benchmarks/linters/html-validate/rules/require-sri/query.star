load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    e = select.ast("element")
    return e.has(field("attribute", "attribute", static_name = "src", string_decoded = not_(""))).no(field("attribute", "attribute", static_name = "integrity")).has(e.qualified_name.is_("html:script"))

def arm1():
    e = select.ast("element")
    return e.has(field("attribute", "attribute", static_name = "rel", string_decoded = "stylesheet"), field("attribute", "attribute", static_name = "href", string_decoded = not_(""))).no(field("attribute", "attribute", static_name = "integrity")).has(e.qualified_name.is_("html:link"))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["require-sri"]),
)
