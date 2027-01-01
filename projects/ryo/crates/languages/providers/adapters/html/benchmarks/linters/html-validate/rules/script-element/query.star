load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    e = select.ast("element")
    return e.has(child("start-tag")).no(child("end-tag")).has(e.qualified_name.is_("html:script"))

QUERY = query(
    arm0(),
    suppress = suppress(["script-element"]),
)
