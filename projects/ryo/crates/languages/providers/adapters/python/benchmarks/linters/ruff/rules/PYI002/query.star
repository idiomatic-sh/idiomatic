load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    t = field("test", not_(["compare", "bool-op"]))
    return select.glob("**", path_matches = r"\.pyi$").ast("if").has(t).emit(t)

def arm1():
    t = field("values", not_("compare"))
    return select.glob("**", path_matches = r"\.pyi$").ast("if").has(field("test", "bool-op").has(t)).emit(t)

def arm2():
    t = field("test", "compare")
    return select.glob("**", path_matches = r"\.pyi$").ast("if").has(t.count(field("comparators"), gt(1))).emit(t)

def arm3():
    t = field("values", "compare")
    return select.glob("**", path_matches = r"\.pyi$").ast("if").has(field("test", "bool-op").has(t.count(field("comparators"), gt(1)))).emit(t)

def arm4():
    t = field("test", "compare")
    return select.glob("**", path_matches = r"\.pyi$").ast("if").has(t.has(field("left", not_(["name", "attribute", "subscript"])))).emit(t)

def arm5():
    t = field("values", "compare")
    return select.glob("**", path_matches = r"\.pyi$").ast("if").has(field("test", "bool-op").has(t.has(field("left", not_(["name", "attribute", "subscript"]))))).emit(t)

def arm6():
    t = field("test", "compare")
    l = field("left", ["name", "attribute"])
    return select.glob("**", path_matches = r"\.pyi$").ast("if").has(t.has(l)).has(l.qualified_name.is_(not_(["sys.version_info", "sys.platform"]))).emit(t)

def arm7():
    t = field("values", "compare")
    l = field("left", ["name", "attribute"])
    return select.glob("**", path_matches = r"\.pyi$").ast("if").has(field("test", "bool-op").has(t.has(l))).has(l.qualified_name.is_(not_(["sys.version_info", "sys.platform"]))).emit(t)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
        arm6(),
        arm7(),
    ],
    suppress = suppress(["PYI002"]),
)
