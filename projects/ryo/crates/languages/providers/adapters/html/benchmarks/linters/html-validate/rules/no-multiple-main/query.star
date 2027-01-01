load("html/html-validate/html-validate-directives.star", "suppress")

def arm0():
    e = select.ast("element")
    return e.no(field("attribute", "attribute", static_name = "hidden")).has(e.qualified_name.is_("html:main"), prior_count_in_file(e.static_name).is_(gt(0)))

QUERY = query(
    arm0(),
    suppress = suppress(["no-multiple-main"]),
)
