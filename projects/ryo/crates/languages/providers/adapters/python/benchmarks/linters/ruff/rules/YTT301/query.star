load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    v = field("value", ["name", "attribute"])
    idx = field("slice", "constant")
    return select.ast("subscript").has(v, idx).has(v.qualified_name.is_("sys.version"), idx.numeric_float.is_(0), idx.numeric_value.is_(0)).emit(v)

QUERY = query(
    arm0(),
    suppress = suppress(["YTT301"]),
)
