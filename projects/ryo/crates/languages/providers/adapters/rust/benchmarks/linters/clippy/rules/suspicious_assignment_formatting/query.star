def arm0():
    a = field("lhs")
    op = field("op", "eq")
    b = field("rhs", "prefix-expr")
    x = field("expr")
    return select.ast("bin-expr").has(a, op, b.has(x)).has(op.end.is_(b.start)).emit(a).span(a.end, x.start)

QUERY = query(
    arm0(),
    suppress = suppress_scoped("clippy::suspicious_assignment_formatting,clippy::suspicious,clippy::all"),
)
