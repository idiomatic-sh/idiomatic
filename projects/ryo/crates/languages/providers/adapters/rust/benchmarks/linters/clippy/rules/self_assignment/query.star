def arm0():
    a = field("lhs", through = ("paren-expr", "expr"))
    b = field("rhs", through = ("paren-expr", "expr"))
    return select.ast("bin-expr", tag = "eq").has(a, b).has(a.expression_key.is_(b.expression_key), a.expression_pure.is_(1))

QUERY = query(
    arm0(),
    suppress = suppress_scoped("clippy::self_assignment,clippy::correctness,clippy::all"),
)
