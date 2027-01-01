load("markdown/markdownlint/directives.star", "suppress")

def arm0():
    f = select.ast("fenced-code-block")
    v_prev = prior()
    return f.has(v_prev).has((f.line - v_prev.end_line).is_(lt(2)))

def arm1():
    f = select.ast("fenced-code-block")
    close = child("code-fence")
    nxt = before()
    return f.has(close.last(), nxt.first()).has((nxt.line - f.end_line).is_(lt(2))).emit(close)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["MD031", "blanks-around-fences"]),
)
