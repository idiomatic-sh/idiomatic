load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    t = field("target", "name")
    ann = field("annotation", ["name", "attribute"])
    return select.ast("ann-assign").has(t, ann).has(t.static_name.matches(r"^_"), t.binding_reads.is_(0), ann.qualified_name.is_(["typing.TypeAlias", "typing_extensions.TypeAlias"])).emit(t)

def arm1():
    t = field("name", "name")
    return select.ast("type-alias").has(t).has(t.static_name.matches(r"^_"), t.binding_reads.is_(0)).emit(t)

def arm2():
    t = field("target", "name")
    return select.glob("**", path_matches = not_(r"\.pyi$")).ast("class-def").has(field("body", "ann-assign").has(t)).emit(t)

def arm3():
    t = field("name", "name")
    return select.glob("**", path_matches = not_(r"\.pyi$")).ast("class-def").has(field("body", "type-alias").has(t)).emit(t)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    unless = [
        arm2(),
        arm3(),
    ],
    suppress = suppress(["PYI047"]),
)
