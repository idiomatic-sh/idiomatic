load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    e = select.ast("element")
    return e.has(parent("element", static_name = not_("head"))).has(e.qualified_name.is_(["html:base", "html:title"]))

def arm1():
    e = select.ast("element")
    return e.has(parent("element", static_name = not_(["ul", "ol", "menu", "template"]))).has(e.qualified_name.is_("html:li"))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["element-permitted-parent"]),
)
