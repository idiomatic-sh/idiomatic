load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    a = select.ast("attribute")
    return a.has(field("value", ["name", "attribute"], qualified_name = "datetime.timezone")).has(a.qualified_name.is_("datetime.timezone.utc"))

QUERY = query(
    arm0(),
    suppress = suppress(["UP017"]),
)
