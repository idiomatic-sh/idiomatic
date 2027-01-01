load("markdown/markdownlint/directives.star", "suppress")

def arm0():
    t = select.ast("table")
    v_prev = prior()
    return t.has(v_prev).has((t.line - v_prev.end_line).is_(lt(2)))

def arm1():
    t = select.ast("table")
    last_row = child("table-row")
    nxt = before()
    return t.has(last_row.last(), nxt.first()).has((nxt.line - t.end_line).is_(lt(2))).emit(last_row)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["MD058", "blanks-around-tables"]),
)
