load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    e = field("exc", ["name", "attribute"])
    return select.ast("raise").has(e).has(e.qualified_name.is_(["builtins.Exception", "builtins.BaseException"])).emit(e)

def arm1():
    c = field("exc", "call")
    f = field("func", ["name", "attribute"])
    return select.ast("raise").has(c.has(f)).has(f.qualified_name.is_(["builtins.Exception", "builtins.BaseException"])).emit(c)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["TRY002"]),
)
