load("python/ruff/noqa-directives.star", "suppress")

def arm0(branch):
    v = field("value", ["name", "attribute"])
    u = field("upper", "constant")
    base = select.glob("**", path_matches = r"\.pyi$").ast("compare").has(field("left", "subscript").has(v, field("slice", "slice").has(u).no(field("lower"), field("step"))), field("comparators", "tuple")).has(v.qualified_name.is_("sys.version_info"), u.numeric_float.is_(0))
    if branch == 0:
        return base.has(u.numeric_value.is_(1))
    else:
        return base.has(u.numeric_value.is_(2))

def arm1():
    v = field("value", ["name", "attribute"])
    u = field("upper", "constant")
    return select.glob("**", path_matches = r"\.pyi$").ast("compare").has(field("left", "subscript").has(v, field("slice", "slice").has(u).no(field("lower"), field("step"))), field("comparators", "tuple").count(field("elts"), 1)).has(v.qualified_name.is_("sys.version_info"), u.numeric_float.is_(0), u.numeric_value.is_(1))

def arm2():
    v = field("value", ["name", "attribute"])
    u = field("upper", "constant")
    return select.glob("**", path_matches = r"\.pyi$").ast("compare").has(field("left", "subscript").has(v, field("slice", "slice").has(u).no(field("lower"), field("step"))), field("comparators", "tuple").count(field("elts"), 2)).has(v.qualified_name.is_("sys.version_info"), u.numeric_float.is_(0), u.numeric_value.is_(2))

QUERY = query(
    [arm0(branch) for branch in range(2)],
    unless = [
        arm1(),
        arm2(),
    ],
    suppress = suppress(["PYI005"]),
)
