load("markdown/markdownlint/directives.star", "suppress")

def arm0():
    h = select.ast("heading")
    return h.has(h.numeric_value.is_(gt((prev_in_file(h.numeric_value) + 1))))

def arm1():
    h = select.ast("heading")
    fm = child("front-matter")
    return h.has(ancestor("document").has(fm)).has(first_in_file(h.start).is_(h.start), h.numeric_value.is_(gt(2)), fm.static_name.matches(r"(?im)^\s*title\s*:"))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["MD001", "heading-increment"]),
)
