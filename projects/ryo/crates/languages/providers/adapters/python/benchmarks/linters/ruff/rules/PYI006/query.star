load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    l = field("left", ["name", "attribute"])
    return select.ast("compare", tag = ["lessequal", "greater", "eqequal", "notequal", "name-token"]).has(l, parent("if")).count(field("comparators"), 1).has(l.qualified_name.is_("sys.version_info"))

def arm1():
    l = field("left", ["name", "attribute"])
    return select.ast("compare", tag = ["lessequal", "greater", "eqequal", "notequal", "name-token"]).has(l, parent("elif-else-clause")).count(field("comparators"), 1).has(l.qualified_name.is_("sys.version_info"))

def arm2():
    l = field("left", ["name", "attribute"])
    return select.ast("compare", tag = ["lessequal", "greater", "eqequal", "notequal", "name-token"]).has(l, parent("bool-op").has(parent("if"))).count(field("comparators"), 1).has(l.qualified_name.is_("sys.version_info"))

def arm3():
    l = field("left", ["name", "attribute"])
    return select.ast("compare", tag = ["lessequal", "greater", "eqequal", "notequal", "name-token"]).has(l, parent("bool-op").has(parent("elif-else-clause"))).count(field("comparators"), 1).has(l.qualified_name.is_("sys.version_info"))

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
    suppress = suppress(["PYI006"]),
)
