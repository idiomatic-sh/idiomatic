load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    e = select.ast("element")
    return e.has(e.qualified_name.is_("html:style"))

QUERY = query(
    arm0(),
    suppress = suppress(["no-style-tag"]),
)
