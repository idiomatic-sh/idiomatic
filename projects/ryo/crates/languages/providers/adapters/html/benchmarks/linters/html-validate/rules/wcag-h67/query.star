load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    title_attr = select.ast("attribute")
    return title_attr.has(parent("element", qualified_name = "html:img").has(field("attribute", "attribute", static_name = "alt", string_decoded = ""))).has(title_attr.static_name.is_("title"), title_attr.string_decoded.matches(r"."))

QUERY = query(
    arm0(),
    suppress = suppress(["wcag/h67"]),
)
