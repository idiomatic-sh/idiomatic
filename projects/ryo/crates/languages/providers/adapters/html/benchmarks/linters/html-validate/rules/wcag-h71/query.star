load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    e = select.ast("element")
    return e.no(child("element", qualified_name = "html:legend")).has(e.qualified_name.is_("html:fieldset"))

QUERY = query(
    arm0(),
    suppress = suppress(["wcag/h71"]),
)
