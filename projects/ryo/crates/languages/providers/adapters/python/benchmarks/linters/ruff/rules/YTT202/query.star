load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    f = select.ast("attribute")
    return f.has(field("attr", "identifier", text = "PY3")).has(f.qualified_name.is_("six.PY3"))

def arm1():
    f = select.ast("name")
    return f.has(declaration("alias").has(field("name", "identifier", text = "PY3"))).has(f.qualified_name.is_("six.PY3"))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["YTT202"]),
)
