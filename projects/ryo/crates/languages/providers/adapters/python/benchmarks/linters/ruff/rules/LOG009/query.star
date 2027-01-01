load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    f = select.ast(["name", "attribute"])
    return f.has(f.qualified_name.is_("logging.WARN"))

QUERY = query(
    arm0(),
    suppress = suppress(["LOG009"]),
)
