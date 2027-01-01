load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    a = field("targets", "attribute")
    v = field("value", "name")
    return select.ast("assign").has(a.has(v)).count(field("targets"), 1).has(v.static_name.is_("os"), a.static_name.is_("environ")).emit(a)

QUERY = query(
    arm0(),
    suppress = suppress(["B003"]),
)
