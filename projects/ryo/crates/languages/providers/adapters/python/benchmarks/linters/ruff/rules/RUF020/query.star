load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    m = field("left", ["name", "attribute"])
    return select.ast("bin-op", tag = "vbar").has(m).has(m.qualified_name.is_(["typing.Never", "typing.NoReturn", "typing_extensions.Never", "typing_extensions.NoReturn", "_typeshed.Never", "_typeshed.NoReturn"])).emit(m)

def arm1():
    m = field("right", ["name", "attribute"])
    return select.ast("bin-op", tag = "vbar").has(m).has(m.qualified_name.is_(["typing.Never", "typing.NoReturn", "typing_extensions.Never", "typing_extensions.NoReturn", "_typeshed.Never", "_typeshed.NoReturn"])).emit(m)

def arm2():
    u = field("value", ["name", "attribute"])
    m = field("elts", ["name", "attribute"])
    return select.ast("subscript").has(u.first(), field("slice", "tuple").has(m).count(field("elts"), gt(1))).has(u.qualified_name.is_(["typing.Union", "typing_extensions.Union", "_typeshed.Union"]), m.qualified_name.is_(["typing.Never", "typing.NoReturn", "typing_extensions.Never", "typing_extensions.NoReturn", "_typeshed.Never", "_typeshed.NoReturn"])).emit(m)

def arm3():
    f = field("func", ["name", "attribute"])
    m = contains(["name", "attribute"])
    return select.ast("call").has(f, child("call-arguments").has(child("keyword").has(field("value").has(m).first()))).has(f.qualified_name.is_("builtins.bool")).emit(m)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    unless = arm3(),
    suppress = suppress(["RUF020"]),
)
