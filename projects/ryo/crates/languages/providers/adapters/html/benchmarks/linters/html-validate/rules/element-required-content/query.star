load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    e = select.ast("element")
    return e.no(child("element", static_name = "title")).has(e.qualified_name.is_("html:head"), e.end.is_(gt(e.start)))

def arm1():
    e = select.ast("element")
    return e.no(child("element", static_name = "summary")).has(e.qualified_name.is_("html:details"))

def arm2():
    e = select.ast("element")
    return e.no(child("element", static_name = ["h1", "h2", "h3", "h4", "h5", "h6"])).has(e.qualified_name.is_("html:hgroup"))

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["element-required-content"]),
)
