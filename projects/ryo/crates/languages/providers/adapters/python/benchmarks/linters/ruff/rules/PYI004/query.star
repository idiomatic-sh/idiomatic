load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    v = field("left", ["name", "attribute"])
    return select.glob("**", path_matches = r"\.pyi$").ast("compare").has(v, field("comparators", "tuple").no(field("elts", not_("constant")), field("elts", "constant", text = ["True", "False", "None", "..."])).count(field("elts"), gt(2)), parent("if")).count(field("comparators"), 1).has(v.qualified_name.is_("sys.version_info"))

def arm1():
    v = field("left", ["name", "attribute"])
    return select.glob("**", path_matches = r"\.pyi$").ast("compare").has(v, field("comparators", "tuple").no(field("elts", not_("constant")), field("elts", "constant", text = ["True", "False", "None", "..."])).count(field("elts"), gt(2)), parent("bool-op").has(parent("if"))).count(field("comparators"), 1).has(v.qualified_name.is_("sys.version_info"))

def arm2(branch):
    v = field("value", ["name", "attribute"])
    u = field("upper", "constant")
    base = select.glob("**", path_matches = r"\.pyi$").ast("compare").has(field("left", "subscript").has(v, field("slice", "slice").has(u).no(field("lower"), field("step"))), field("comparators", "tuple").no(field("elts", not_("constant")), field("elts", "constant", text = ["True", "False", "None", "..."])).count(field("elts"), gt(2)), parent("if")).count(field("comparators"), 1).has(v.qualified_name.is_("sys.version_info"), u.numeric_float.is_(0))
    if branch == 0:
        return base.has(u.numeric_value.is_(1))
    else:
        return base.has(u.numeric_value.is_(2))

def arm3(branch):
    v = field("value", ["name", "attribute"])
    u = field("upper", "constant")
    base = select.glob("**", path_matches = r"\.pyi$").ast("compare").has(field("left", "subscript").has(v, field("slice", "slice").has(u).no(field("lower"), field("step"))), field("comparators", "tuple").no(field("elts", not_("constant")), field("elts", "constant", text = ["True", "False", "None", "..."])).count(field("elts"), gt(2)), parent("bool-op").has(parent("if"))).count(field("comparators"), 1).has(v.qualified_name.is_("sys.version_info"), u.numeric_float.is_(0))
    if branch == 0:
        return base.has(u.numeric_value.is_(1))
    else:
        return base.has(u.numeric_value.is_(2))

def arm4(branch):
    e = field("elts", "constant")
    base = select.glob("**", path_matches = r"\.pyi$").ast("compare").has(field("comparators", "tuple").has(e))
    if branch == 0:
        return base.has(e.numeric_float.is_(1))
    else:
        return base.has(e.numeric_digits.matches(r"[jJ]$"))

QUERY = query(
    [arm0(), arm1()] + [arm2(branch) for branch in range(2)] + [arm3(branch) for branch in range(2)],
    unless = [arm4(branch) for branch in range(2)] + [select.glob("**", path_matches = r"\.pyi$").ast("compare").has(field("comparators", "tuple").has(field("elts", "constant").has(child(["string-part", "bytes-part"]))))],
    suppress = suppress(["PYI004"]),
)
