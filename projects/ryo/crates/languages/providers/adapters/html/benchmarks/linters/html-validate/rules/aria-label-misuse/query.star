load("html/html-validate/aria-label-elements.star", "ARIA_LABEL_ALLOWED_ELEMENTS")
load("html/html-validate/html-elements.star", "KNOWN_HTML_ELEMENTS")
load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    e = select.ast("element")
    a = field("attribute", "attribute", static_name = ["aria-label", "aria-labelledby"])
    return e.has(a).no(field("attribute", "attribute", static_name = ["role", "tabindex"])).has(e.qualified_name.starts_with("html:"), e.static_name.is_(KNOWN_HTML_ELEMENTS), e.static_name.is_(not_(ARIA_LABEL_ALLOWED_ELEMENTS)), e.static_name.is_(not_(["a", "audio", "video", "object"]))).emit(a)

def arm1():
    e = select.ast("element")
    a = field("attribute", "attribute", static_name = ["aria-label", "aria-labelledby"])
    return e.has(a).no(field("attribute", "attribute", static_name = ["role", "tabindex"]), field("attribute", "attribute", static_name = "href")).has(e.qualified_name.is_("html:a")).emit(a)

def arm2():
    e = select.ast("element")
    a = field("attribute", "attribute", static_name = ["aria-label", "aria-labelledby"])
    return e.has(a).no(field("attribute", "attribute", static_name = ["role", "tabindex"]), field("attribute", "attribute", static_name = "controls")).has(e.qualified_name.is_(["html:audio", "html:video"])).emit(a)

def arm3():
    e = select.ast("element")
    a = field("attribute", "attribute", static_name = ["aria-label", "aria-labelledby"])
    return e.has(a).no(field("attribute", "attribute", static_name = ["role", "tabindex"]), field("attribute", "attribute", static_name = "usemap")).has(e.qualified_name.is_("html:object")).emit(a)

def arm4():
    e = select.ast("element")
    a = field("attribute", "attribute", static_name = ["aria-label", "aria-labelledby"])
    t = field("attribute", "attribute", static_name = "type")
    return e.has(a, t.has(t.string_decoded.matches(r"(?i)^hidden$"))).no(field("attribute", "attribute", static_name = ["role", "tabindex"])).has(e.qualified_name.is_("html:input")).emit(a)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
    ],
    suppress = suppress(["aria-label-misuse"]),
)
