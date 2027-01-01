load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    v = field("value", ["name", "attribute"])
    u = field("upper", "constant")
    return select.ast("subscript").has(v, field("slice", "slice").has(u).no(field("lower"), field("step"))).has(v.qualified_name.is_("sys.version"), u.numeric_float.is_(0), u.numeric_value.is_(1)).emit(v)

QUERY = query(
    arm0(),
    suppress = suppress(["YTT303"]),
)
