def arm0():
    n = field("expr", "if-expr")
    return select.ast("stmt-list").has(field("statements", "expr-stmt").has(n.has(field("then-branch", "block-expr").has(child("stmt-list").no(child(), child(["comment", "semicolon"])))).no(field("else-branch"), contains("let-expr"))).no(child("semicolon"))).emit(n)

QUERY = query(
    arm0(),
    suppress = suppress_scoped("clippy::needless_ifs,clippy::complexity,clippy::all"),
)
