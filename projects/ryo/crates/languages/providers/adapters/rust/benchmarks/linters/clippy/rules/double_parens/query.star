def arm0():
    n = field("args", "paren-expr")
    return select.ast("arg-list").has(n).no(child(["comment", "comma"])).emit(n)

QUERY = query(
    [
        select.ast("paren-expr").has(field("expr", ["paren-expr", "tuple-expr"])).no(child(["comment", "comma"])),
        arm0(),
    ],
    suppress = suppress_scoped("clippy::double_parens,clippy::complexity,clippy::all"),
)
