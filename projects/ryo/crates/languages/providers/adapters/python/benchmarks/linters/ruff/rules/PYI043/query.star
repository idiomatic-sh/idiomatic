load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    t = field("target", "name")
    a = field("annotation", ["name", "attribute"])
    return select.ast("ann-assign").has(t, a).has(a.qualified_name.is_(["typing.TypeAlias", "typing_extensions.TypeAlias"]), t.static_name.matches(r"^_.*[a-z]T[0-9]?$")).emit(t)

def arm1():
    t = field("name", "name")
    return select.ast("type-alias").has(t).has(t.static_name.matches(r"^_.*[a-z]T[0-9]?$")).emit(t)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["PYI043"]),
)
