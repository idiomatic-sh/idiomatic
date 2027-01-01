def arm0():
    n = field("start", "paren-expr")
    return select.ast("range-expr").has(n.has(field("expr", "literal", through = ("paren-expr", "expr")).no(child("float-number", matches = r"^[0-9][0-9_]*(?:\.[0-9_]*|[eE][+-]?[0-9_]+)$")))).emit(n)

def arm1():
    n = field("end", "paren-expr")
    return select.ast("range-expr").has(n.has(field("expr", "literal", through = ("paren-expr", "expr")))).emit(n)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress_scoped("clippy::needless_parens_on_range_literals,clippy::style,clippy::all"),
)
