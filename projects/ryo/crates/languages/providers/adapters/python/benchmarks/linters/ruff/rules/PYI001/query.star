load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    t = field("targets", "name")
    c = field("value", "call")
    f = field("func", ["name", "attribute"])
    return select.glob("**", path_matches = r"\.pyi$").ast("assign").has(t, c.has(f).first()).no(ancestor(["function-def", "async-function-def"])).count(field("targets"), 1).has(t.static_name.matches(not_(r"^_")), f.qualified_name.is_(["typing.TypeVar", "typing.ParamSpec", "typing.TypeVarTuple", "typing_extensions.TypeVar", "typing_extensions.ParamSpec", "typing_extensions.TypeVarTuple"])).emit(c)

def arm1():
    c = field("value", "call")
    f = field("func", ["name", "attribute"])
    return select.glob("**", path_matches = r"\.pyi$").ast("assign").has(field("targets", not_("name")), c.has(f).first()).no(ancestor(["function-def", "async-function-def"])).count(field("targets"), 1).has(f.qualified_name.is_(["typing.TypeVar", "typing.ParamSpec", "typing.TypeVarTuple", "typing_extensions.TypeVar", "typing_extensions.ParamSpec", "typing_extensions.TypeVarTuple"])).emit(c)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["PYI001"]),
)
