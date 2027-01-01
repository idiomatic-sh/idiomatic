load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    l = field("left", ["name", "attribute"])
    return select.ast("bin-op", tag = "rightshift").has(l).has(l.qualified_name.is_("builtins.print")).emit(l)

QUERY = query(
    arm0(),
    suppress = suppress(["F633"]),
)
