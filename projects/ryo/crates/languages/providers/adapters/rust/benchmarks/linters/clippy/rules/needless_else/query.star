def arm0():
    t = field("then-branch", "block-expr")
    e = child("else-kw")
    b = field("else-branch", "block-expr")
    return select.ast("if-expr").has(t, e, b.has(child("stmt-list").no(child(), child(["comment", "semicolon"])))).has(between(t, e).matches(r"^\s*$"), between(e, b).matches(r"^\s*$")).emit(e).span(e, b)

QUERY = query(
    arm0(),
    suppress = suppress_scoped("clippy::needless_else,clippy::style,clippy::all"),
)
