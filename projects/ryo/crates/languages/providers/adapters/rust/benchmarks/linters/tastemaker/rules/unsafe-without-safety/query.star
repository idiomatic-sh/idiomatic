def safety_ancestor_unless(has_leading):
    u = contains(["block-expr", "impl"]).has(child("unsafe-kw"))
    anc = select.ast(["let-stmt", "expr-stmt", "fn", "impl", "const", "static"])
    if has_leading:
        return anc.has(leading("comment", matches = r"SAFETY:"), u).emit(u)
    return anc.has(child("comment", matches = r"SAFETY:").no(prev(not_("attr"))), u).emit(u)

QUERY = query(
    select.ast(["block-expr", "impl"]).has(child("unsafe-kw")).no(
        leading("comment", matches = r"SAFETY:"),
        child("comment", matches = r"SAFETY:").no(prev(not_("attr"))),
    ),
    unless = [
        safety_ancestor_unless(True),
        safety_ancestor_unless(False),
    ],
)
