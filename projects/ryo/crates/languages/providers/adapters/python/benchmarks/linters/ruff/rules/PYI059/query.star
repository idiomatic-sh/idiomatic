load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    b = select.ast(["name", "attribute"])
    a = parent("call-arguments")
    return b.has(before(not_("keyword")).first(), a.has(parent("class-def"))).has(b.qualified_name.is_(["typing.Generic", "typing_extensions.Generic"])).emit(a)

def arm1():
    b = field("value", ["name", "attribute"])
    a = parent("call-arguments")
    return select.ast("subscript").has(b, before(not_("keyword")).first(), a.has(parent("class-def"))).has(b.qualified_name.is_(["typing.Generic", "typing_extensions.Generic"])).emit(a)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["PYI059"]),
)
