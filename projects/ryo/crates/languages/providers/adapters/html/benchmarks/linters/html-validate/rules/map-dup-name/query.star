load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    e = select.ast("element")
    a = field("attribute", "attribute", static_name = "name")
    return e.has(a).has(e.qualified_name.is_("html:map"), a.string_decoded.is_(not_("")), prior_count_in_file(a.string_decoded).is_(gt(0))).emit(a)

QUERY = query(
    arm0(),
    suppress = suppress(["map-dup-name"]),
)
