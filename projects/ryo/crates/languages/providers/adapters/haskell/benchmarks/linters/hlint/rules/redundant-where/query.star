load("haskell/hlint/hlint-directives.star", "suppress")

def arm0():
    kw = child("kw-where")
    return select.ast(["function", "bind"]).has(kw).no(field("binds")).emit(kw)

QUERY = query(
    [
        select.ast("local-binds").no(field("decl")),
        arm0(),
    ],
    suppress = suppress(["Redundant where"]),
)
