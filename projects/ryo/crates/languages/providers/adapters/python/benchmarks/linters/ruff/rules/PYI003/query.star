load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    v = field("value", ["name", "attribute"])
    return select.glob("**", path_matches = r"\.pyi$").ast("compare").has(field("left", "subscript").has(v.first()), parent("if")).count(field("comparators"), 1).has(v.qualified_name.is_("sys.version_info"))

def arm1():
    v = field("value", ["name", "attribute"])
    return select.glob("**", path_matches = r"\.pyi$").ast("compare").has(field("left", "subscript").has(v.first()), parent("bool-op").has(parent("if"))).count(field("comparators"), 1).has(v.qualified_name.is_("sys.version_info"))

def arm2():
    v = field("left", ["name", "attribute"])
    return select.glob("**", path_matches = r"\.pyi$").ast("compare").has(v, parent("if")).count(field("comparators"), 1).has(v.qualified_name.is_("sys.version_info"))

def arm3():
    v = field("left", ["name", "attribute"])
    return select.glob("**", path_matches = r"\.pyi$").ast("compare").has(v, parent("bool-op").has(parent("if"))).count(field("comparators"), 1).has(v.qualified_name.is_("sys.version_info"))

def arm4():
    v = field("value", ["name", "attribute"])
    z = field("slice", "constant")
    n = field("comparators", "constant")
    return select.glob("**", path_matches = r"\.pyi$").ast("compare").has(field("left", "subscript").has(v.first(), z), n).count(field("comparators"), 1).has(v.qualified_name.is_("sys.version_info"), z.numeric_float.is_(0), z.numeric_value.is_(0), n.numeric_float.is_(0), n.numeric_digits.matches(r"^[0-9]"), n.numeric_digits.matches(not_(r"[jJ]$")))

def arm5():
    v = field("left", ["name", "attribute"])
    return select.glob("**", path_matches = r"\.pyi$").ast("compare").has(v, field("comparators", "tuple").no(field("elts", not_("constant")), field("elts", "constant", text = ["True", "False", "None", "..."]), field("elts", "constant").has(child(["string-part", "bytes-part"])), field("elts", "constant").has(child("number", matches = r"[\.eEjJ]")))).count(field("comparators"), 1).has(v.qualified_name.is_("sys.version_info"))

def arm6(branch):
    v = field("value", ["name", "attribute"])
    u = field("upper", "constant")
    base = select.glob("**", path_matches = r"\.pyi$").ast("compare").has(field("left", "subscript").has(v.first(), field("slice", "slice").has(u).no(field("lower"), field("step"))), field("comparators", "tuple").no(field("elts", not_("constant")), field("elts", "constant", text = ["True", "False", "None", "..."]), field("elts", "constant").has(child(["string-part", "bytes-part"])), field("elts", "constant").has(child("number", matches = r"[\.eEjJ]")))).count(field("comparators"), 1).has(v.qualified_name.is_("sys.version_info"), u.numeric_float.is_(0))
    if branch == 0:
        return base.has(u.numeric_value.is_(1))
    else:
        return base.has(u.numeric_value.is_(2))

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
    unless = [arm4(), arm5()] + [arm6(branch) for branch in range(2)],
    suppress = suppress(["PYI003"]),
)
