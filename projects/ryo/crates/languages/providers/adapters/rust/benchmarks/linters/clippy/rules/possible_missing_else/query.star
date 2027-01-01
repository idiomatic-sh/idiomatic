def arm0():
    a = field("statements", "expr-stmt")
    b = field("tail-expr", ["if-expr", "block-expr"])
    return select.ast("stmt-list").has(a.has(field("expr", "if-expr")).no(child("semicolon")), b.no(child(["async-kw", "const-kw", "gen-kw", "try-kw"]))).has(between(a, b).matches(r"^[^\S\n]*$")).emit(a).span(a.end, b.start)

def arm1():
    b = field("expr", ["if-expr", "block-expr"])
    a = prior("expr-stmt")
    return select.ast("stmt-list").has(field("statements", "expr-stmt").has(b.no(child(["async-kw", "const-kw", "gen-kw", "try-kw"])), a.has(field("expr", "if-expr")).no(child("semicolon")))).has(between(a, b).matches(r"^[^\S\n]*$")).emit(a).span(a.end, b.start)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress_scoped("clippy::possible_missing_else,clippy::suspicious,clippy::all"),
)
