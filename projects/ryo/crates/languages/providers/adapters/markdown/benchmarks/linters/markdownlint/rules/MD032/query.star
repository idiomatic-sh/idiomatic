load("markdown/markdownlint/directives.star", "suppress")

def arm0():
    l = select.ast("list")
    v_prev = prior()
    return l.has(v_prev).no(parent("list-item")).has((l.line - v_prev.end_line).is_(lt(2)))

def arm1():
    l = select.ast("list")
    nxt = before()
    return l.has(nxt.first()).no(parent("list-item")).has((nxt.line - l.end_line).is_(lt(2)))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["MD032", "blanks-around-lists"]),
)
