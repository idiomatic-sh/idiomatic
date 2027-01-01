load("markdown/markdownlint/directives.star", "suppress")

def arm0():
    r = select.ast("table-row")
    t = parent("table")
    return r.has(t).has(r.numeric_value.is_(not_(t.numeric_value)))

QUERY = query(
    arm0(),
    suppress = suppress(["MD056", "table-column-count"]),
)
