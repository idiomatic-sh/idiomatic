load("json/eslint-json/eslint-directives.star", "suppress")

def arm0():
    v = field("value", ["string", "number", "boolean", "null"])
    return select.ast("json-text").has(v).emit(v)

QUERY = query(
    arm0(),
    suppress = suppress(["top-level-interop"]),
)
