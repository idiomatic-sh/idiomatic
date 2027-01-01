load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    l = field("left", "subscript")
    v = field("value", ["name", "attribute"])
    idx = field("slice", "constant")
    r = field("comparators", "constant")
    return select.ast("compare", tag = ["eqequal", "notequal"]).has(l.has(v.first(), idx), r).count(field("comparators"), 1).has(v.qualified_name.is_("sys.version_info"), idx.numeric_float.is_(0), idx.numeric_value.is_(0), r.numeric_float.is_(0), r.numeric_value.is_(3)).emit(l)

QUERY = query(
    arm0(),
    suppress = suppress(["YTT201"]),
)
