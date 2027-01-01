load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    e = select.ast("element")
    a = field("attribute", "attribute", static_name = ["aria-dropeffect", "aria-grabbed"])
    return e.has(a).has(e.qualified_name.starts_with("html:"), e.static_name.is_(not_(["base", "head", "html", "link", "meta", "noscript", "script", "slot", "style", "template", "title"]))).emit(a)

QUERY = query(
    arm0(),
    suppress = suppress(["no-deprecated-aria-attr"]),
)
