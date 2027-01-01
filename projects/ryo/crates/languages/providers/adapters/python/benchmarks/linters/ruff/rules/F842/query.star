load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    t = field("target", "name")
    return select.ast("ann-assign").has(ancestor(["function-def", "async-function-def"], outside = "class-def"), t).no(field("value")).has(t.binding_reads.is_(0), t.binding_writes.is_(0), t.binding_access.is_("declaration"), t.static_name.matches(not_(r"^(?:_+|_+[a-zA-Z0-9_]*[a-zA-Z0-9]+)$"))).emit(t)

QUERY = query(
    arm0(),
    suppress = suppress(["F842"]),
)
