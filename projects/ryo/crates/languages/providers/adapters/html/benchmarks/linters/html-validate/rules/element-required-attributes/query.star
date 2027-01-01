load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    e = select.ast("element")
    return e.no(field("attribute", "attribute", static_name = "lang")).has(e.qualified_name.is_("html:html"), e.end.is_(gt(e.start)))

def arm1():
    e = select.ast("element")
    return e.no(field("attribute", "attribute", static_name = "src")).has(e.qualified_name.is_(["html:img", "html:track", "html:embed"]))

def arm2():
    e = select.ast("element")
    return e.no(field("attribute", "attribute", static_name = "title")).has(e.qualified_name.is_(["html:iframe", "html:frame"]))

def arm3():
    e = select.ast("element")
    return e.no(field("attribute", "attribute", static_name = "name")).has(e.qualified_name.is_("html:map"))

def arm4():
    e = select.ast("element")
    return e.no(field("attribute", "attribute", static_name = "data")).has(e.qualified_name.is_("html:object"))

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
    ],
    suppress = suppress(["element-required-attributes"]),
)
