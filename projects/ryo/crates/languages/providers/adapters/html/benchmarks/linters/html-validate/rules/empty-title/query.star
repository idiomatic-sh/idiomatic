load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    e = select.ast("element")
    return e.has(e.qualified_name.is_("html:title"))

def arm1():
    e = select.ast("element")
    t = child("text")
    return e.has(t).has(e.qualified_name.is_("html:title"), t.string_decoded.matches(r"\S"))

QUERY = query(
    arm0(),
    unless = arm1(),
    suppress = suppress(["empty-title"]),
)
