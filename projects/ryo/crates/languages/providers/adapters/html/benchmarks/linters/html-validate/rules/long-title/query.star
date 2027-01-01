load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    e = select.ast("element")
    t = child("text")
    return e.has(t).has(e.qualified_name.is_("html:title"), char_len(t.string_decoded).is_(gt(70)))

QUERY = query(
    arm0(),
    suppress = suppress(["long-title"]),
)
