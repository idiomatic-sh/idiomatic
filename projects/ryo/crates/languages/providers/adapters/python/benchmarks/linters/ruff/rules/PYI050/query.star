load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    a = field("annotation", ["name", "attribute"])
    return select.glob("**", path_matches = r"\.pyi$").ast("arg").has(a).has(a.qualified_name.is_(["typing.NoReturn", "typing_extensions.NoReturn"])).emit(a)

def arm1():
    c = field("annotation", "constant")
    inner = field("value", ["name", "attribute"])
    return select.glob("**", path_matches = r"\.pyi$").ast("arg").has(c.has(inner)).has(inner.qualified_name.is_(["typing.NoReturn", "typing_extensions.NoReturn"])).emit(c)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["PYI050"]),
)
