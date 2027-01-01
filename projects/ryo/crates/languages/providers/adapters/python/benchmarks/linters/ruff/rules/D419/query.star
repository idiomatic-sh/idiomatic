load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    e = select.ast("expr")
    c = field("value", "constant")
    return e.has(
        parent(["module", "function-def", "async-function-def", "class-def"]),
        c.has(child("string-part").has(child("string", matches = r"(?is)^[ru]?(?:\x22\x22\x22\s*\x22\x22\x22|'''\s*'''|\x22\s*\x22|'\s*')$")).first()).count(child("string-part"), 1),
    ).has(e.field_index.is_(0)).emit(c)

QUERY = query(
    arm0(),
    suppress = suppress(["D419"]),
)
