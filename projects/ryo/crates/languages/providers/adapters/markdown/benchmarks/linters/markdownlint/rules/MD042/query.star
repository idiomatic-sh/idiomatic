load("markdown/markdownlint/directives.star", "suppress")

def arm0():
    l = select.ast("link")
    return l.has(l.static_name.matches(r"^\s*#?\s*$"))

QUERY = query(
    arm0(),
    suppress = suppress(["MD042", "no-empty-links"]),
)
