load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    u = field("slice", "subscript")
    v = field("value", ["name", "attribute"])
    return select.ast("subscript").has(u.has(v, field("slice", ["name", "attribute", "subscript"]))).has(v.qualified_name.is_(["typing.Unpack", "typing_extensions.Unpack"])).emit(u)

def arm1():
    u = field("elts", "subscript")
    v = field("value", ["name", "attribute"])
    return select.ast("subscript").has(field("slice", "tuple").has(u.has(v, field("slice", ["name", "attribute", "subscript"])))).has(v.qualified_name.is_(["typing.Unpack", "typing_extensions.Unpack"])).emit(u)

def arm2():
    u = field("annotation", "subscript")
    v = field("value", ["name", "attribute"])
    return select.ast("arguments").has(field("vararg", "arg").has(u.has(v, field("slice", ["name", "attribute", "subscript"])))).has(v.qualified_name.is_(["typing.Unpack", "typing_extensions.Unpack"])).emit(u)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["UP044"]),
)
