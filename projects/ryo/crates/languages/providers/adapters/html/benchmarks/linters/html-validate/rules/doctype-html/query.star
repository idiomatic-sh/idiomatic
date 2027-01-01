load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    d = select.ast("document-type")
    return d.has(d.static_name.is_(not_("html")))

def arm1():
    d = select.ast("document-type")
    return d.has(d.qualified_name.matches(r"."))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["doctype-html"]),
)
