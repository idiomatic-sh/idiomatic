load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    e = select.ast("element")
    return e.no(field("attribute", "attribute", static_name = "src"), field("attribute", "attribute", static_name = "nonce", string_decoded = not_(""))).has(e.qualified_name.is_("html:script"))

def arm1():
    e = select.ast("element")
    return e.no(field("attribute", "attribute", static_name = "nonce", string_decoded = not_(""))).has(e.qualified_name.is_("html:style"))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["require-csp-nonce"]),
)
