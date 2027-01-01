load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    v = field("value", "name")
    return select.ast("ann-assign").has(field("target", "attribute").has(v)).no(field("value")).has(v.static_name.is_(not_("self")))

QUERY = query(
    [
        select.ast("ann-assign").has(field("target", "subscript").has(field("value", "name"))).no(field("value")),
        arm0(),
    ],
    suppress = suppress(["B032"]),
)
