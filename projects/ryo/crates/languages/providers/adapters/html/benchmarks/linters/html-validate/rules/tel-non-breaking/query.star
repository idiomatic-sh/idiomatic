load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    a = select.ast("element")
    href = field("attribute", "attribute", static_name = "href")
    t = contains("characters", capture = r"([ -])")
    return a.has(href.has(href.string_decoded.matches(r"^tel:")), t).has(a.static_name.is_("a"), a.qualified_name.is_("html:a")).emit(t)

QUERY = query(
    arm0(),
    suppress = suppress(["tel-non-breaking"]),
)
