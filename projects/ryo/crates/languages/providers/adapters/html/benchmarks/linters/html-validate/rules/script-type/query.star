load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    a = select.ast("attribute")
    return a.has(parent("element", qualified_name = "html:script")).has(a.static_name.is_("type"), a.string_decoded.matches(r"^(?:|application/ecmascript|application/javascript|text/ecmascript|text/javascript)(?:;.*)?$"))

QUERY = query(
    arm0(),
    suppress = suppress(["script-type"]),
)
