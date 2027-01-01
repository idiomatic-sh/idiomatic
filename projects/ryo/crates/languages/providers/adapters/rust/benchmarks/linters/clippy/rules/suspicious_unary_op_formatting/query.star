def arm0():
    a = field("lhs")
    op = field("op", ["plus", "minus", "star", "slash", "percent", "amp", "pipe", "caret", "shl", "shr", "l-angle", "r-angle", "amp2", "pipe2", "eq2", "neq", "lteq", "gteq"])
    b = field("rhs", "prefix-expr")
    x = field("expr")
    return select.ast("bin-expr").has(a, op, b.has(x)).has(op.end.is_(b.start), between(a, x).matches(r" $")).emit(a).span(a.end, x.start)

QUERY = query(
    arm0(),
    suppress = suppress_scoped("clippy::suspicious_unary_op_formatting,clippy::suspicious,clippy::all"),
)
