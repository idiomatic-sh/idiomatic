load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    l = field("left", ["name", "attribute"])
    return select.glob("**", path_matches = r"\.pyi$").ast("compare", tag = ["less", "lessequal", "greater", "greaterequal", "name-token"]).has(l).has(l.qualified_name.is_("sys.platform"))

def arm1():
    l = field("left", ["name", "attribute"])
    return select.glob("**", path_matches = r"\.pyi$").ast("compare").has(l, field("comparators", not_("constant"))).has(l.qualified_name.is_("sys.platform"))

def arm2():
    l = field("left", ["name", "attribute"])
    return select.glob("**", path_matches = r"\.pyi$").ast("compare").has(l, field("comparators", "constant").no(child("string-part"))).has(l.qualified_name.is_("sys.platform"))

def arm3():
    l = field("left", ["name", "attribute"])
    return select.glob("**", path_matches = r"\.pyi$").ast("compare").has(l).count(field("comparators"), gt(1)).has(l.qualified_name.is_("sys.platform"))

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
    suppress = suppress(["PYI007"]),
)
