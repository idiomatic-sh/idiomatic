def arm0():
    start = child("let-kw")
    end = child("semicolon")
    return select.ast("let-stmt").has(field("ty", "infer-type"), start.first(), end.last()).emit(start).span(start, end)

QUERY = query(
    arm0(),
    suppress = suppress_scoped("clippy::let_with_type_underscore,clippy::complexity,clippy::all"),
)
