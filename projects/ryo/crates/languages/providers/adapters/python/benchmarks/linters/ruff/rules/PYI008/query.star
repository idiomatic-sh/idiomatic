load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    l = field("left", ["name", "attribute"])
    r = field("comparators", "constant")
    return select.glob("**", path_matches = r"\.pyi$").ast("compare", tag = ["eqequal", "notequal"]).has(l, r.has(child("string-part"))).has(l.qualified_name.is_("sys.platform"), r.string_decoded.is_(not_(["linux", "win32", "cygwin", "darwin"]))).emit(r)

QUERY = query(
    arm0(),
    suppress = suppress(["PYI008"]),
)
