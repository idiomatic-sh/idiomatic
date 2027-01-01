load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    e = select.ast("element")
    return e.has(e.qualified_name.is_(["html:h1", "html:h2", "html:h3", "html:h4", "html:h5", "html:h6"]))

def arm1():
    e = select.ast("element")
    t = contains("text")
    return e.has(t).has(e.qualified_name.is_(["html:h1", "html:h2", "html:h3", "html:h4", "html:h5", "html:h6"]), t.string_decoded.matches(r"\S"))

def arm2():
    e = select.ast("element")
    alt = field("attribute", "attribute", static_name = "alt")
    return e.has(contains("element", static_name = "img").has(alt)).has(e.qualified_name.is_(["html:h1", "html:h2", "html:h3", "html:h4", "html:h5", "html:h6"]), alt.string_decoded.matches(r"\S"))

QUERY = query(
    arm0(),
    unless = [
        arm1(),
        arm2(),
    ],
    suppress = suppress(["empty-heading"]),
)
