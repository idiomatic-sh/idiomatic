load("markdown/markdownlint/directives.star", "suppress")

def arm0():
    h = select.ast("heading")
    v_prev = prior()
    return h.has(v_prev).has((h.line - v_prev.end_line).is_(lt(2)))

def arm1():
    h = select.ast("heading")
    nxt = before()
    return h.has(nxt.first()).has((nxt.line - h.end_line).is_(lt(2)))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["MD022", "blanks-around-headings"]),
)
