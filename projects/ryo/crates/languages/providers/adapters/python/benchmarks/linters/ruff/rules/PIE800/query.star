load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    s = select.ast("doublestar", text = "**")
    d = field("values", "dict", start = ge(s.end))
    return s.has(parent("dict").has(d.first())).has(between(s, d).matches(r"^[\s(]*$")).emit(d)

QUERY = query(
    arm0(),
    suppress = suppress(["PIE800"]),
)
