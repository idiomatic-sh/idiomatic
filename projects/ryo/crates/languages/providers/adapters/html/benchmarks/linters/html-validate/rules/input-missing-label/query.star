load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    e = select.ast("element")
    t = field("attribute", "attribute", static_name = "type")
    al = field("attribute", "attribute", static_name = ["aria-label", "aria-labelledby"])
    return e.no(ancestor("element", qualified_name = "html:label"), field("attribute", "attribute", static_name = "hidden"), field("attribute", "attribute", static_name = "aria-hidden", string_decoded = "true"), ancestor("element").has(field("attribute", "attribute", static_name = "aria-hidden", string_decoded = "true")), ancestor("element").has(field("attribute", "attribute", static_name = "hidden")), t.has(t.string_decoded.matches(r"(?i)^(?:hidden|submit|reset|button|image)$")), al.has(al.string_decoded.matches(r"\S")), field("attribute", "attribute", static_name = "id", binding_reads = gt(0))).has(e.qualified_name.is_(["html:input", "html:select", "html:textarea"]))

QUERY = query(
    arm0(),
    suppress = suppress(["input-missing-label"]),
)
