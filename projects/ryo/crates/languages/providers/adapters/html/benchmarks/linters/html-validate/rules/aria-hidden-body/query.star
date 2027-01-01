load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    a = select.ast("attribute")
    return a.has(parent("element", static_name = "body")).has(a.static_name.is_("aria-hidden"), a.string_decoded.is_("true"))

QUERY = query(
    arm0(),
    suppress = suppress(["aria-hidden-body"]),
)
