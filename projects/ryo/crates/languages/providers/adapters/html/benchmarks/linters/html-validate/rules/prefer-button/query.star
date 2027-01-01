load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    a = select.ast("attribute")
    return a.has(parent("element", qualified_name = "html:input")).has(a.static_name.is_("type"), a.string_decoded.is_(["button", "submit", "reset", "image"]))

QUERY = query(
    arm0(),
    suppress = suppress(["prefer-button"]),
)
