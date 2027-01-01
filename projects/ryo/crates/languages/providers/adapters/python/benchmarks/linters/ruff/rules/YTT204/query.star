load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    l = field("left", ["name", "attribute"])
    r = field("comparators", "constant")
    return select.ast("compare", tag = ["less", "lessequal", "greater", "greaterequal"]).has(l, r).count(field("comparators"), 1).has(l.qualified_name.is_("sys.version_info.minor"), r.numeric_float.is_(0), r.numeric_digits.matches(not_(r"[jJ]$"))).emit(l)

QUERY = query(
    arm0(),
    suppress = suppress(["YTT204"]),
)
