load("markdown/markdownlint/directives.star", "suppress")

def arm0():
    return select.ast("heading", numeric_value = 1).has(
        after("heading", numeric_value = 1).first(),
    )

def arm1():
    fm = after("front-matter").first()
    return select.ast("heading", numeric_value = 1).has(
        fm.has(fm.static_name.matches(r"(?im)^\s*title\s*:")),
    )

QUERY = query(
    [arm0(), arm1()],
    suppress = suppress(["MD025", "single-title", "single-h1"]),
)
