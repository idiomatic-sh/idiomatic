load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0():
    sel = child("keyword", matches = r"(?i)^select$")
    item = child("select-item")
    return select.ast("select").has(sel, item.first()).count(child("select-item"), gt(1)).has(item.line.is_(sel.line))

def arm1():
    i2 = child("select-item")
    i1 = after("select-item")
    return select.ast("select").has(i2.has(i1.last())).count(child("select-item"), gt(1)).has(i2.line.is_(i1.end_line))

def arm2():
    sel = child("keyword", matches = r"(?i)^select$")
    item = child("select-item")
    return select.ast("select").has(sel, item.first()).count(child("select-item"), 1).has(item.line.is_(not_(sel.line)))

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["LT09"]),
)
