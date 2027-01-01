load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    c = select.ast("attribute")
    return c.has(parent("element", qualified_name = "html:meta").has(field("attribute", "attribute", static_name = "http-equiv", string_decoded = "refresh"))).has(c.static_name.is_("content"), c.string_decoded.matches(not_(r"^0\s*;\s*(?i)url=\S")))

QUERY = query(
    arm0(),
    suppress = suppress(["meta-refresh"]),
)
