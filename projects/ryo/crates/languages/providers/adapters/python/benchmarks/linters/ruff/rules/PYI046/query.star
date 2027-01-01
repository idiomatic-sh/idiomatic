load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    cls = select.ast("class-def")
    n = field("name", "identifier")
    b = contains(["name", "attribute"])
    return cls.has(n, b.has(parent("call-arguments"))).has(cls.static_name.matches(r"^_"), cls.binding_reads.is_(0), b.qualified_name.is_(["typing.Protocol", "typing_extensions.Protocol"])).emit(n)

def arm1():
    cls = select.ast("class-def")
    n = field("name", "identifier")
    b = field("value", ["name", "attribute"])
    return cls.has(n, contains("subscript").has(b, parent("call-arguments"))).has(cls.static_name.matches(r"^_"), cls.binding_reads.is_(0), b.qualified_name.is_(["typing.Protocol", "typing_extensions.Protocol"])).emit(n)

def arm2():
    n = field("name", "identifier")
    return select.glob("**", path_matches = not_(r"\.pyi$")).ast("class-def").has(field("body", "class-def").has(n)).emit(n)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    unless = arm2(),
    suppress = suppress(["PYI046"]),
)
