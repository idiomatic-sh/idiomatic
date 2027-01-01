def arm0():
    n = child("let-kw")
    end = child("semicolon")
    a = child("ident", matches = not_(r"^[A-Z]"))
    b = field("expr", "path-expr", through = ("paren-expr", "expr"))
    return select.ast("let-stmt").has(n.first(), end.last(), field("initializer", "match-expr", through = ("paren-expr", "expr")).has(child("match-kw", text = "match").first(), child("match-arm-list").has(child("match-arm").has(field("pat", "tuple-struct-pat").has(child("path").no(contains("self-type-kw")), contains("ident-pat").has(field("name", "name").has(a.first()))), b.has(child("path").no(child("path")))).first()).count(child("match-arm"), 1))).has(a.text.is_(b.text)).emit(n).span(n, end)

def arm1():
    n = child("let-kw")
    end = child("semicolon")
    a = child("ident", matches = not_(r"^[A-Z]"))
    b = field("tail-expr", "path-expr", through = ("paren-expr", "expr"))
    return select.ast("let-stmt").has(n.first(), end.last(), field("initializer", "match-expr", through = ("paren-expr", "expr")).has(child("match-kw", text = "match").first(), child("match-arm-list").has(child("match-arm").has(field("pat", "tuple-struct-pat").has(child("path").no(contains("self-type-kw")), contains("ident-pat").has(field("name", "name").has(a.first()))), field("expr", "block-expr").has(contains("stmt-list").has(b.has(child("path").no(child("path")))).no(field("statements")).first()).no(child("unsafe-kw"))).first()).count(child("match-arm"), 1))).has(a.text.is_(b.text)).emit(n).span(n, end)

def unless_block_has_stmts():
    n = child("let-kw")
    end = child("semicolon")
    return select.ast("let-stmt").has(
        n.first(),
        end.last(),
        field("initializer", "match-expr", through = ("paren-expr", "expr")).has(
            child("match-arm-list").has(
                child("match-arm").has(
                    field("expr", "block-expr").has(contains(["expr-stmt", "let-stmt"])),
                ).first(),
            ),
        ),
    ).emit(n).span(n, end)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    unless = unless_block_has_stmts(),
    suppress = suppress_scoped("clippy::infallible_destructuring_match,clippy::style,clippy::all"),
)
