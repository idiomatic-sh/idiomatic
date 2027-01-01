def arm0():
    a = field("then-branch")
    e = child("else-kw")
    b = field("else-branch", "block-expr")
    return select.ast("if-expr").has(a, e, b).has(between(a, e).matches(r"^\s*$"), between(e, b).matches(r"^\s*\n\s*$"), (e.line - a.end_line).is_(not_(1))).emit(a).span(a.end, b.start)

def arm1():
    a = field("then-branch")
    e = child("else-kw")
    b = field("else-branch", "if-expr")
    return select.ast("if-expr").has(a, e, b).has(between(a, e).matches(r"^\s*$"), between(e, b).matches(r"^\s*\n\s*$")).emit(a).span(a.end, b.start)

def arm2():
    a = field("then-branch")
    e = child("else-kw")
    b = field("else-branch", "block-expr")
    return select.ast("if-expr").has(a, e, b).has(between(a, e).matches(r"^\s*$"), between(e, b).matches(r"^\s*\n\s*$"), (b.line - e.line).is_(gt(1))).emit(a).span(a.end, b.start)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress_scoped("clippy::suspicious_else_formatting,clippy::suspicious,clippy::all"),
)
