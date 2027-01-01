load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    x = select.ast(["name", "attribute"])
    return x.has(x.qualified_name.is_(["typing.Text", "typing_extensions.Text"]))

QUERY = query(
    arm0(),
    suppress = suppress(["UP019"]),
)
