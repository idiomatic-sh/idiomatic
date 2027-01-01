load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    a = select.ast("attribute")
    return a.has(parent("element", qualified_name = ["html:button", "html:input", "html:select", "html:textarea", "html:summary"]).no(field("attribute", "attribute", static_name = "disabled"), field("attribute", "attribute", static_name = "tabindex", numeric_value = lt(0)))).has(a.static_name.is_("aria-hidden"), a.string_decoded.is_("true"))

def arm1():
    e = select.ast("element")
    return e.has(ancestor("element").has(field("attribute", "attribute", static_name = "aria-hidden", string_decoded = "true"))).no(field("attribute", "attribute", static_name = "disabled"), field("attribute", "attribute", static_name = "tabindex", numeric_value = lt(0))).has(e.qualified_name.is_(["html:button", "html:input", "html:select", "html:textarea", "html:summary"]))

def arm2():
    e = select.ast("element")
    return e.has(field("attribute", "attribute", static_name = "href"), ancestor("element").has(field("attribute", "attribute", static_name = "aria-hidden", string_decoded = "true"))).no(field("attribute", "attribute", static_name = "tabindex", numeric_value = lt(0))).has(e.qualified_name.is_("html:a"))

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["hidden-focusable"]),
)
