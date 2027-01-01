load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    f = field("func", ["name", "attribute"])
    return select.ast("call").has(f).has(f.qualified_name.is_("py.path.local")).emit(f)

QUERY = query(
    arm0(),
    suppress = suppress(["PTH124"]),
)
