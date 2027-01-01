load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    l = field("left", ["name", "attribute"])
    r = field("comparators", "constant")
    return select.ast("compare", tag = ["less", "lessequal", "greater", "greaterequal"]).has(l, r.has(child("string-part"))).count(field("comparators"), 1).has(l.qualified_name.is_("sys.version"), r.string_decoded.matches(r"(?s)^[\x00-\x7f]$")).emit(l)

QUERY = query(
    arm0(),
    suppress = suppress(["YTT302"]),
)
