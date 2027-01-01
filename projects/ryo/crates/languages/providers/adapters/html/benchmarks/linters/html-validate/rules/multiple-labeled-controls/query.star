load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    e = select.ast("element")
    return e.count(contains("element", qualified_name = ["html:button", "html:input", "html:meter", "html:output", "html:progress", "html:select", "html:textarea"]), gt(1)).has(e.qualified_name.is_("html:label"))

QUERY = query(
    arm0(),
    suppress = suppress(["multiple-labeled-controls"]),
)
