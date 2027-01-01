load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    cls = select.ast("class-def")
    n = field("name", "identifier")
    b = contains(["name", "attribute"])
    return cls.has(n, b.has(parent("call-arguments"))).has(cls.static_name.matches(r"^_"), cls.binding_reads.is_(0), b.qualified_name.is_(["typing.TypedDict", "typing_extensions.TypedDict"])).emit(n)

def arm1():
    t = field("targets", "name")
    f = field("func", ["name", "attribute"])
    return select.ast("assign").has(t, field("value", "call").has(f).first()).count(field("targets"), 1).has(t.static_name.matches(r"^_"), t.binding_reads.is_(0), f.qualified_name.is_(["typing.TypedDict", "typing_extensions.TypedDict"])).emit(t)

def arm2():
    n = field("name", "identifier")
    return select.glob("**", path_matches = not_(r"\.pyi$")).ast("class-def").has(field("body", "class-def").has(n)).emit(n)

def arm3():
    t = field("targets", "name")
    return select.glob("**", path_matches = not_(r"\.pyi$")).ast("class-def").has(field("body", "assign").has(t)).emit(t)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    unless = [
        arm2(),
        arm3(),
    ],
    suppress = suppress(["PYI049"]),
)
