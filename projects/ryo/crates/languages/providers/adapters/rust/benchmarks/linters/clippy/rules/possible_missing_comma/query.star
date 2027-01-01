def arm0():
    a = field("lhs")
    op = field("op", ["minus", "star", "amp2"])
    return select.ast("array-expr").has(child("bin-expr").has(a, op)).no(child("semicolon")).has(op.line.is_(gt(a.end_line)), op.column.is_(le(a.column)), between(a, op).matches(r"^\s")).emit(a).span(a.end, a.end)

QUERY = query(
    arm0(),
    suppress = suppress_scoped("clippy::possible_missing_comma,clippy::correctness,clippy::all"),
)
