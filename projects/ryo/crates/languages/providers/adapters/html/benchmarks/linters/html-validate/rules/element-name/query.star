load("html/html-validate/html-elements.star", "KNOWN_HTML_ELEMENTS")
load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    e = select.ast("element")
    return e.has(e.static_name.is_(not_(KNOWN_HTML_ELEMENTS)), e.static_name.matches(not_(r"^[^:]+:.+$")), e.static_name.matches(not_(r"^[a-z][a-z0-9._-]*-[a-z0-9._-]*$")), e.qualified_name.matches(r"^html:"))

QUERY = query(
    arm0(),
    suppress = suppress(["element-name"]),
)
