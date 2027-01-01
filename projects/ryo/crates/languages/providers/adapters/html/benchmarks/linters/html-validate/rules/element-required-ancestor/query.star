load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    e = select.ast("element")
    return e.no(ancestor("element", static_name = ["map", "template"])).has(e.qualified_name.is_("html:area"))

def arm1():
    e = select.ast("element")
    return e.no(ancestor("element", static_name = ["dl", "template"])).has(e.qualified_name.is_(["html:dt", "html:dd"]))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["element-required-ancestor"]),
)
