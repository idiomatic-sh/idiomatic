def unless_in_or_pat():
    r = contains("ref-pat", outside = ["or-pat", "let-stmt", "match-arm", "for-expr", "param"])
    return select.ast(["or-pat", "let-stmt", "match-arm", "for-expr", "param"]).has(
        child("pipe"),
        r,
    ).emit(r)

QUERY = query(
    select.ast("ref-pat").has(contains("ref-kw")).no(child("mut-kw")),
    unless = [
        select.ast("ref-pat").has(contains("at")),
        select.ast("ref-pat").has(contains("ident-pat").no(child("ref-kw"))),
        unless_in_or_pat(),
    ],
    suppress = suppress_scoped("clippy::needless_borrowed_reference,clippy::complexity,clippy::all"),
)
