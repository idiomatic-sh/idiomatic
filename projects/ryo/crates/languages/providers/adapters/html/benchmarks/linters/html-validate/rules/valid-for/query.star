load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    a = select.ast("attribute")
    return a.has(parent("element", qualified_name = "html:label"), declaration("element", qualified_name = not_(["html:button", "html:input", "html:meter", "html:output", "html:progress", "html:select", "html:textarea"]))).has(a.static_name.is_("for"))

def arm1():
    a = select.ast("attribute")
    return a.has(parent("element", qualified_name = "html:label"), declaration("element", qualified_name = "html:input").has(field("attribute", "attribute", static_name = "type", string_decoded = "hidden"))).has(a.static_name.is_("for"))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["valid-for"]),
)
