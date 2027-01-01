load("go/revive/revive-directives.star", "suppress")

def arm0(branch):
    b = field("body", "block")
    s1 = child()
    s2 = child()
    base = select.ast(["function-declaration", "method-declaration", "func-literal"]).has(b.has(child("statement-list").has(s1.first(), s2.last())))
    if branch == 0:
        return base.has(s1.line.is_(gt((b.line + 1)))).emit(b)
    else:
        return base.has(b.end_line.is_(gt((s2.end_line + 1)))).emit(b)

QUERY = query(
    [arm0(branch) for branch in range(2)],
    suppress = suppress(["empty-lines"]),
)
