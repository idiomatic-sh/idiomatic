load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    t = field("targets", "name")
    v = field("value", "name")
    return select.ast("assign").has(t, v.first()).count(field("targets"), 1).has(t.static_name.is_("__metaclass__"), v.static_name.is_("type"))

QUERY = query(
    arm0(),
    suppress = suppress(["UP001"]),
)
