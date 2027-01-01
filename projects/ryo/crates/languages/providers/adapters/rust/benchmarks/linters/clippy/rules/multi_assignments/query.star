QUERY = query(
    [
        select.ast("bin-expr", tag = "eq").has(child("bin-expr", through = ("paren-expr", "expr"), tag = "eq")),
        select.ast("bin-expr", tag = "eq").has(field("rhs", "block-expr", through = ("paren-expr", "expr")).has(contains("stmt-list").has(field("tail-expr", "bin-expr", through = ("paren-expr", "expr"), tag = "eq")).no(field("statements"))).no(child(["async-kw", "const-kw", "try-kw"]))),
    ],
    unless = select.ast("bin-expr", tag = "eq").has(field("rhs", "block-expr", through = ("paren-expr", "expr")).has(contains(["expr-stmt", "let-stmt"]))),
    suppress = suppress_scoped("clippy::multi_assignments,clippy::suspicious,clippy::all"),
)
