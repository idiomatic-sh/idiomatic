load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    f = field("func", ["name", "attribute"])
    return select.ast("call").has(f).no(ancestor("constant")).has(f.qualified_name.is_("builtins.eval"))

QUERY = query(
    arm0(),
    suppress = suppress(["S307", "PGH001"]),
)
