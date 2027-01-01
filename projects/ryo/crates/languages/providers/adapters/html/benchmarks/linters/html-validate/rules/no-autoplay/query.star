load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    a = select.ast("attribute")
    return a.has(parent("element", qualified_name = ["html:audio", "html:video"])).has(a.static_name.is_("autoplay"))

QUERY = query(
    arm0(),
    suppress = suppress(["no-autoplay"]),
)
