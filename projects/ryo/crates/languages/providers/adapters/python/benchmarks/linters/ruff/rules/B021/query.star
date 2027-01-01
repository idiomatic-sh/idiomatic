load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    s = field("body", "expr")
    return select.ast(["module", "function-def", "async-function-def", "class-def"]).has(s.has(field("value", "joined-str"))).has(s.field_index.is_(0)).emit(s)

QUERY = query(
    arm0(),
    suppress = suppress(["B021"]),
)
