load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    e = select.ast("element")
    return e.no(field("attribute", "attribute", static_name = ["aria-label", "aria-labelledby"], string_decoded = not_(""))).has(e.qualified_name.is_("html:dialog"))

def arm1():
    e = select.ast("element")
    return e.has(field("attribute", "attribute", static_name = "role", string_decoded = ["dialog", "alertdialog"])).no(field("attribute", "attribute", static_name = ["aria-label", "aria-labelledby"], string_decoded = not_(""))).has(e.qualified_name.is_(not_("html:dialog")))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["dialog-name"]),
)
