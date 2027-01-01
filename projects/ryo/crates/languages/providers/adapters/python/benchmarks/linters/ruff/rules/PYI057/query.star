load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    a = select.ast("attribute")
    return a.has(a.qualified_name.is_(["typing.ByteString", "collections.abc.ByteString"]))

def arm1():
    a = field("names", "alias")
    return select.ast("import-from").has(field("module", "identifier", text = ["typing", "collections.abc"]), a.has(field("name", "identifier", text = "ByteString"))).no(child("dot")).emit(a)

def arm2():
    a = field("names", "alias")
    return select.ast("import").has(a.has(field("name", "identifier", text = ["typing.ByteString", "collections.abc.ByteString"]))).emit(a)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["PYI057"]),
)
