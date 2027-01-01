load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    f = field("func", ["name", "attribute"])
    return select.ast("call").has(f).no(contains(not_("keyword"), outside = "call").has(parent("call-arguments"))).has(f.qualified_name.is_("contextlib.suppress"))

QUERY = query(
    arm0(),
    suppress = suppress(["B022"]),
)
